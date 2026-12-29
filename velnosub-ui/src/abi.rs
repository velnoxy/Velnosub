//! velnosub Faz 4 (P4.2) — C ABI köprüsü + sanallaştırılmış altyazı grid'i.
//!
//! libvelnosub-abi.so üzerinden çekirdek: init/open/line_text/line_times/
//! edit_line/save/close. Grid görünümü ScrollArea::show_rows ile sadece
//! görünen satırları çizer (egui sanallaştırması); metinler açılışta
//! önceden çekilir (çekim maliyeti ABI başına C-str kopyasıdır).
//! Düzenleme her hücre değişiminde edit_line ile çekirdek Commit hattına
//! girer (P2.2/CLI kanalıyla aynı yol).

use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::OnceLock;

use eframe::egui;
use egui::{CentralPanel, Color32, Panel, RichText, ScrollArea, TextEdit};

use crate::layout::{self, Yerlesim};
use crate::ass_tags;
use crate::presence::{self, Dosya, Presence};

/// P8.1: gömülü Material Icons kod noktaları (assets/MaterialIcons-Regular.ttf).
/// egui varsayılan yazı tiplerinde bu aralık boştur; font lib.rs'te ailelere
/// son sıradan eklenir, böylece metin glifleri bozulmadan ikonlar çözülür.
mod ikon {
	pub const PLAY: &str = "\u{e037}";
	pub const PAUSE: &str = "\u{e034}";
	pub const STOP: &str = "\u{e047}";
	pub const SKIP_PREV: &str = "\u{e045}";
	pub const SKIP_NEXT: &str = "\u{e044}";
	pub const OPEN: &str = "\u{e2c8}";
	pub const SAVE: &str = "\u{e161}";
	pub const UNDO: &str = "\u{e166}";
	pub const REDO: &str = "\u{e15a}";
	pub const SEARCH: &str = "\u{e8b6}";
	pub const SETTINGS: &str = "\u{e8b8}";
	pub const ADD: &str = "\u{e145}";
	pub const DELETE: &str = "\u{e872}";
	pub const COPY: &str = "\u{e14d}";
	pub const CLOSE: &str = "\u{e5cd}";
	pub const PALETTE: &str = "\u{e40a}";
	pub const AUTOMATION: &str = "\u{e87b}";
	pub const SUBTITLES: &str = "\u{e048}";
	pub const VIDEO: &str = "\u{e04b}";
	pub const AUDIO: &str = "\u{e3a1}";
	pub const TEXT: &str = "\u{e262}";
	pub const BOLD: &str = "\u{e238}";
	pub const ITALIC: &str = "\u{e23f}";
	pub const UNDERLINE: &str = "\u{e249}";
	pub const STRIKE: &str = "\u{e257}";
	pub const TUNE: &str = "\u{e429}";
	pub const ARROW_BACK: &str = "\u{e5c4}";
	pub const ARROW_FWD: &str = "\u{e5c8}";
	pub const YENI: &str = "\u{e89c}";
	pub const GIT: &str = "\u{e55c}";
	pub const YAKIN: &str = "\u{e8ff}";
	pub const UZAK: &str = "\u{e900}";
	pub const BASA: &str = "\u{e5dc}";
	pub const SONA: &str = "\u{e5dd}";
	pub const BASI_AL: &str = "\u{ea77}";
	pub const SONU_AL: &str = "\u{e9ba}";
	pub const GORUNENLER: &str = "\u{e162}";
	pub const SAHNE: &str = "\u{e02c}";
	pub const KAREYE: &str = "\u{e3b4}";
	pub const HIZALA: &str = "\u{ea0a}";
	pub const OZELLIK: &str = "\u{e873}";
	pub const EK: &str = "\u{e226}";
	pub const FONT: &str = "\u{e167}";
	pub const SAAT: &str = "\u{e8b5}";
	pub const STIL_ASISTANI: &str = "\u{e41d}";
	pub const CEVIRI: &str = "\u{e8e2}";
	pub const COZUNURLUK: &str = "\u{e85b}";
	pub const ZAMAN_DUZELT: &str = "\u{e425}";
	pub const KANJI: &str = "\u{e02f}";
	pub const YAZIM: &str = "\u{e8ce}";
	pub const GIZLE: &str = "\u{e8f5}";
	pub const SOL: &str = "\u{e5cb}";
	pub const SAG: &str = "\u{e5cc}";
	pub const SATIR_CAL: &str = "\u{e039}";
	pub const ONCE: &str = "\u{e05b}";
	pub const SONRA: &str = "\u{e058}";
	pub const SONA_KADAR: &str = "\u{e31c}";
	pub const PAY_ON: &str = "\u{e020}";
	pub const PAY_SON: &str = "\u{e01f}";
	pub const ONAY: &str = "\u{e5ca}";
	pub const OTO_ISLE: &str = "\u{e863}";
	pub const OTO_SONRAKI: &str = "\u{ea50}";
	pub const OTO_KAYDIR: &str = "\u{e8d4}";
	pub const SPEKTRUM: &str = "\u{e1b8}";
	pub const KARAOKE: &str = "\u{e029}";
	pub const ARTI: &str = "\u{e1b7}";
	pub const TASI: &str = "\u{e89f}";
	pub const DONDUR_Z: &str = "\u{e41a}";
	pub const DONDUR_XY: &str = "\u{e84d}";
	pub const PERSPEKTIF: &str = "\u{e3ec}";
	pub const OLCEK: &str = "\u{e56b}";
	pub const KIRP: &str = "\u{e3be}";
	pub const VEKTOR: &str = "\u{ebbb}";
	pub const ACILIR: &str = "\u{e5c5}";
	pub const YATAY: &str = "\u{e8ff}";
	pub const DIKEY: &str = "\u{ea16}";
	pub const DUZEY: &str = "\u{e050}";
	pub const BAGLI: &str = "\u{e157}";
	pub const BAGSIZ: &str = "\u{e16f}";
}

mod ayarlar;
mod cizim;
mod gorsel;
mod izgara;
mod kapsayici;
pub(crate) mod komutlar;
pub(crate) mod klavye;
mod pencereler;
mod cozucu;
mod paneller;
mod ses;
mod perspektif;
mod betikler;
mod eklentiler;

use gorsel::{TasiUc, VektorKip};
use pencereler::{metin_duzenle, EkDurum, Gorunum};
use perspektif::PerspectiveEdit;

extern "C" {
	fn velnosub_abi_init(config_json_path: *const c_char) -> c_int;
	fn velnosub_abi_new_document() -> c_int;
	fn velnosub_ui_open_document(in_path: *const c_char, encoding: *const c_char) -> c_int;
	fn velnosub_abi_event_count(h: c_int) -> c_int;
	fn velnosub_abi_style_count(h: c_int) -> c_int;
	fn velnosub_abi_read_rows(h: c_int, rows: *mut std::ffi::c_void, read: ReadRow) -> c_int;
	fn velnosub_abi_line_margins(h: c_int, idx: c_int, left: c_int, right: c_int, vertical: c_int) -> c_int;
	fn velnosub_abi_edit_line(h: c_int, idx: c_int, text: *const c_char) -> c_int;
	fn velnosub_abi_line_meta_set(h: c_int, idx: c_int, stil: *const c_char,
		aktor: *const c_char, etki: *const c_char, yorum: c_int, katman: c_int,
	) -> c_int;
	fn velnosub_abi_line_times_set(h: c_int, idx: c_int, ms_bas: i64, ms_son: i64) -> c_int;
	fn velnosub_abi_snapshot(h: c_int) -> c_int;
	fn velnosub_abi_list_macros(
		shim: *const c_char, script: *const c_char, out: *mut c_char, size: c_int,
	) -> c_int;
	#[cfg(target_os = "android")]
	fn velnosub_abi_list_filters(
		shim: *const c_char, script: *const c_char, out: *mut c_char, size: c_int,
	) -> c_int;
	fn velnosub_abi_macro_start(
		handle: c_int, row: c_int, shim: *const c_char, script: *const c_char,
		name: *const c_char, path: *const c_char, video: c_int,
		token: *mut c_int, result: *mut c_int,
	) -> c_int;
	fn velnosub_abi_macro_continue(token: c_int, button: c_int, result: *mut c_int) -> c_int;
	fn velnosub_abi_macro_abort(token: c_int);
	// Yalnız Android yolunda çağrılır (filtreli_disari_aktar); host'ta ölü görünür.
	#[cfg_attr(not(target_os = "android"), allow(dead_code))]
	fn velnosub_abi_run_script(
		h: c_int, row: c_int, shim: *const c_char, script: *const c_char,
		name: *const c_char, path: *const c_char,
		video: c_int, filter: c_int,
	) -> c_int;
	fn velnosub_abi_line_insert(h: c_int, idx: c_int, metin: *const c_char,
		bas: *const c_char, son: *const c_char, stil: *const c_char,
	) -> c_int;
	fn velnosub_abi_line_delete(h: c_int, idx: c_int) -> c_int;
	fn velnosub_abi_style_of(h: c_int, idx: c_int, buf: *mut c_char, buflen: c_int) -> c_int;
	fn velnosub_abi_style_edit_size(h: c_int, idx: c_int, size: f64) -> c_int;
	// ABI'nin parçası (abi-smoke ve regresyon testleri kullanır); UI henüz çağırmıyor.
	#[allow(dead_code)]
	fn velnosub_abi_style_edit_name(h: c_int, idx: c_int, name: *const c_char) -> c_int;
	fn velnosub_abi_style_write(h: c_int, idx: c_int, dizge: *const c_char) -> c_int;
	fn velnosub_abi_style_add(h: c_int, ad: *const c_char) -> c_int;
	fn velnosub_abi_style_delete(h: c_int, idx: c_int) -> c_int;
	fn velnosub_abi_dialog_open(spec: *const c_char) -> c_int;
	fn velnosub_abi_dialog_count(h: c_int) -> c_int;
	fn velnosub_abi_dialog_btncount(h: c_int) -> c_int;
	fn velnosub_abi_dialog_ctl(
		h: c_int, idx: c_int, buf: *mut c_char, buflen: c_int,
	) -> c_int;
	fn velnosub_abi_dialog_button(
		h: c_int, idx: c_int, buf: *mut c_char, buflen: c_int,
	) -> c_int;
	fn velnosub_abi_dialog_set(h: c_int, idx: c_int, deger: *const c_char) -> c_int;
	fn velnosub_abi_dialog_show(h: c_int, dugme: c_int) -> c_int;
	#[allow(dead_code)]
	fn velnosub_abi_dialog_showid(h: c_int) -> c_int;
	fn velnosub_abi_dialog_close(h: c_int);
	fn velnosub_ui_save_document(h: c_int, out_path: *const c_char) -> c_int;
	fn velnosub_abi_collect_fonts(h: c_int, entries: *mut std::ffi::c_void, report: ReportFont) -> c_int;
	/// Sistem yazı tipi dizinini arka planda doldurur (toplayıcı ilk açılışta beklemesin).
	fn velnosub_abi_fonts_prewarm() -> c_int;
	fn velnosub_abi_attach_font(h: c_int, filename: *const c_char) -> c_int;
	#[link_name = "velnosub_abi_close"]
	fn kilitsiz_close(h: c_int);
	fn velnosub_abi_last_error() -> *const c_char;
	fn velnosub_ui_open_video(
		path: *const c_char, cancel: extern "C" fn(*const std::ffi::c_void) -> c_int,
		state: *const std::ffi::c_void,
	) -> c_int;
	fn velnosub_abi_video_info(
		h: c_int, buf: *mut c_char, buflen: c_int,
	) -> c_int;
	fn velnosub_abi_video_geom(
		h: c_int, out_w: *mut c_int, out_h: *mut c_int,
		out_fps: *mut f64, out_kare: *mut c_int,
	) -> c_int;
	fn velnosub_abi_video_frame(
		h: c_int, kare: c_int, buf: *mut u8, buflen: c_int,
	) -> c_int;
	fn velnosub_abi_video_timeline(h: c_int, times: *mut c_int, count: c_int) -> c_int;
	fn velnosub_abi_video_keyframes(h: c_int, frames: *mut c_int, count: c_int) -> c_int;
	fn velnosub_abi_video_close(h: c_int);
	/// Süren video dizinlemesinin ilerlemesi, binde (0..1000); bilinmiyorsa -1.
	fn velnosub_abi_video_progress(reset: c_int) -> c_int;
	// P4.6 dilim 1 ABI: libass önizleme (C özneli; alfa deposit dilim 2)
	#[link_name = "velnosub_abi_render_open"]
	fn kilitsiz_render_open(
		h: c_int, gen: c_int, yuk: c_int,
		yol_font: *const c_char, aile_font: *const c_char,
	) -> c_int;
	#[link_name = "velnosub_abi_render_frame"]
	fn kilitsiz_render_frame(
		h: c_int, ms: c_int, buf: *mut u8, buflen: c_int,
	) -> c_int;
	#[link_name = "velnosub_abi_render_close"]
	fn kilitsiz_render_close(h: c_int) -> c_int;
	// P8: typesetting — ASS koordinat boyu + yalnız seçili satır render'ı
	fn velnosub_abi_script_size(
		h: c_int, out_w: *mut c_int, out_h: *mut c_int,
	) -> c_int;
	fn velnosub_abi_resample(h: c_int, width: c_int, height: c_int, aspect_mode: c_int) -> c_int;
	fn velnosub_abi_karaoke_read(h: c_int, row: c_int, out: *mut c_char, capacity: c_int) -> c_int;
	fn velnosub_abi_karaoke_edit(h: c_int, row: c_int, operation: c_int, index: c_int, value: c_int) -> c_int;
	fn velnosub_abi_catalog_store(h: c_int, index: c_int, path: *const c_char) -> c_int;
	fn velnosub_abi_catalog_import(h: c_int, path: *const c_char) -> c_int;
	fn velnosub_abi_kanji_match(h: c_int, row: c_int, offset: c_int, destination: *const c_char,
		source_length: *mut c_int, destination_length: *mut c_int) -> c_int;
	#[link_name = "velnosub_abi_render_line_metin"]
	fn kilitsiz_render_line_metin(
		h: c_int, idx: c_int, metin: *const c_char, ms: c_int,
		buf: *mut u8, buflen: c_int,
	) -> c_int;
	fn velnosub_abi_audio_open(
		path: *const c_char, rate: c_int, ch: c_int,
	) -> c_int;
	fn velnosub_ui_open_audio(
		path: *const c_char, cancel: extern "C" fn(*const std::ffi::c_void) -> c_int,
		cancel_state: *const std::ffi::c_void,
	) -> c_int;
	// P6.4: kutu-içi metin altyazı — akış taraması + seçilen akışı SRT'ye çekme
	fn velnosub_abi_subtitle_examine(path: *const c_char) -> c_int;
	fn velnosub_abi_subtitle_extract(
		path: *const c_char,
		idx: c_int,
		dest: *const c_char,
	) -> c_int;
	fn velnosub_abi_audio_len64(h: c_int) -> i64;
	fn velnosub_abi_audio_info(
		h: c_int, buf: *mut c_char, buflen: c_int,
	) -> c_int;
	fn velnosub_abi_audio_peaks(
		h: c_int, d0: i64, adet: i64, kovalar: c_int,
		minv: *mut i16, maxv: *mut i16,
	) -> c_int;
	fn velnosub_abi_audio_play(h: c_int, d0: i64, adet: i64) -> c_int;
	fn velnosub_abi_audio_state(h: c_int) -> c_int;
	fn velnosub_abi_audio_position(h: c_int) -> i64;
	#[allow(dead_code)] // Task 6 spektrogram paneli bu ucu kullanacak
	fn velnosub_abi_audio_spectrum(
		h: c_int, d0: i64, adet: i64, cols: c_int, rows: c_int,
		out: *mut u8,
	) -> c_int;
	fn velnosub_abi_audio_stop(h: c_int) -> c_int;
	fn velnosub_abi_audio_close(h: c_int);
}

static INIT_OK: OnceLock<bool> = OnceLock::new();

fn last_error() -> String {
	unsafe {
		CStr::from_ptr(velnosub_abi_last_error())
			.to_string_lossy()
			.into_owned()
	}
}

fn document_io_result(result: c_int, failure: &str) -> Result<c_int, String> {
	match result {
		c_int::MIN => Err(failure.into()),
		0.. => Ok(result),
		_ => Err(last_error()),
	}
}

fn write_document(handle: c_int, path: &CStr) -> Result<(), String> {
	document_io_result(
		unsafe { velnosub_ui_save_document(handle, path.as_ptr()) },
		"Altyazı dosyası yazılamadı",
	)
	.map(|_| ())
}

/// Tampon-büyütmeli okuma şeridi: her okuma ABI'sı (line_text/line_times)
/// aynı kuralı izler — tampon yetmezse tam uzunluğu döner.
fn read_cstr(
	read: impl Fn(c_int, *mut c_char, c_int) -> c_int,
	h: c_int,
) -> Result<String, String> {
	let mut len = 256usize;
	loop {
		let mut buf = vec![0u8; len];
		let n = read(h, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int);
		if n < 0 {
			return Err(last_error());
		}
		if (n as usize) < len.saturating_sub(1) {
			buf.truncate(n as usize);
			return Ok(String::from_utf8_lossy(&buf).into_owned());
		}
		len *= 2;
	}
}

/// Satır metnini çekirdeğe yaz (Commit hattı: COMMIT_DIAG_TEXT).
fn edit_line(h: c_int, idx: usize, text: &str) -> Result<(), String> {
	let c = match CString::new(text.to_string()) {
		Ok(c) => c,
		Err(e) => return Err(format!("metin kodlanamadı: {e}")),
	};
	let rc = unsafe { velnosub_abi_edit_line(h, idx as c_int, c.as_ptr()) };
	if rc == 0 {
		Ok(())
	} else {
		Err(last_error())
	}
}

/// Geçici metinle tek satır render'ı (clip/vektör/XY önizlemesi).
fn satir_metin_cek(
	h: c_int,
	idx: usize,
	metin: &str,
	ms: i32,
	buf: &mut [u8],
) -> Result<i32, String> {
	let c = CString::new(metin)
		.map_err(|e| format!("geçici metin kodlanamadı: {e}"))?;
	let n = i32::try_from(buf.len()).map_err(|_| "kare deposu çok büyük")?;
	let rc = unsafe {
		velnosub_abi_render_line_metin(
			h,
			idx as c_int,
			c.as_ptr(),
			ms,
			buf.as_mut_ptr(),
			n,
		)
	};
	if rc < 0 {
		Err(last_error())
	} else {
		Ok(rc)
	}
}

/// P5.4 gece: hat-meta yazısı — None dizge / None sayı = alan DOKUNULMAZ.
fn meta_set(
	h: c_int,
	idx: usize,
	stil: Option<&str>,
	oyuncu: Option<&str>,
	etki: Option<&str>,
	yorum: Option<bool>,
	katman: Option<i32>,
) -> Result<(), String> {
	let c_stil = stil.map(|s| CString::new(s).map_err(|e| e.to_string()))
		.transpose()?;
	let c_oyuncu = oyuncu.map(|s| CString::new(s).map_err(|e| e.to_string()))
		.transpose()?;
	let c_etki = etki.map(|s| CString::new(s).map_err(|e| e.to_string()))
		.transpose()?;
	let rc = unsafe {
		velnosub_abi_line_meta_set(
			h,
			idx as c_int,
			c_stil.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
			c_oyuncu.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
			c_etki.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
			yorum.map_or(-1, |b| if b { 1 } else { 0 }),
			katman.unwrap_or(-1),
		)
	};
	if rc == 0 {
		Ok(())
	} else {
		Err(last_error())
	}
}

/// P5.4 gece: satır zaman yazısı (ms).
fn times_set(h: c_int, idx: usize, ms_bas: i64, ms_son: i64) -> Result<(), String> {
	let rc = unsafe { velnosub_abi_line_times_set(h, idx as c_int, ms_bas, ms_son) };
	if rc == 0 {
		Ok(())
	} else {
		Err(last_error())
	}
}

/// P5.4 gece: satır ekleme — düğüm idx ÖNÜNE (idx == satır sayısı → sona).
/// zamanlar ASS dizgesi ("0:00:01.00"); boş geçilebilir.
fn satir_ekle(
	h: c_int,
	idx: usize,
	text: &str,
	bas_ass: &str,
	son_ass: &str,
	stil: &str,
) -> Result<(), String> {
	let me = CString::new(text).map_err(|e| e.to_string())?;
	let ba = CString::new(bas_ass).map_err(|e| e.to_string())?;
	let so = CString::new(son_ass).map_err(|e| e.to_string())?;
	let st = CString::new(stil).map_err(|e| e.to_string())?;
	let rc = unsafe {
		velnosub_abi_line_insert(h, idx as c_int, me.as_ptr(), ba.as_ptr(),
			so.as_ptr(), st.as_ptr())
	};
	if rc == 0 {
		Ok(())
	} else {
		Err(last_error())
	}
}

/// P5.4 gece: satır silme.
fn satir_sil(h: c_int, idx: usize) -> Result<(), String> {
	let rc = unsafe { velnosub_abi_line_delete(h, idx as c_int) };
	if rc == 0 {
		Ok(())
	} else {
		Err(last_error())
	}
}

/// ASS saat dizgesi → ms ("0:00:01.00" → 1000_; cs = yüzde-saniye).
fn ass_ms(s: &str) -> Result<i64, String> {
	let mut it = s.trim().split(':');
	let h: i64 = it
		.next()
		.ok_or_else(|| format!("saat dizgesi boş: {s}"))?
		.parse()
		.map_err(|e| format!("saat hatası {s}: {e}"))?;
	let m: i64 = it
		.next()
		.ok_or_else(|| format!("saat eksik (m): {s}"))?
		.parse()
		.map_err(|e| format!("dakika hatası {s}: {e}"))?;
	let sn = it
		.next()
		.ok_or_else(|| format!("saat eksik (s): {s}"))?
		.trim();
	let (int_k, cs_k) = match sn.split_once('.') {
		Some((i, c)) => (i, c),
		None => (sn, "00"),
	};
	let sec_k: i64 = int_k.parse().map_err(|e| format!("saniye hatası {s}: {e}"))?;
	let cs: i64 = format!("{:0<2}", cs_k)
		.chars()
		.take(2)
		.collect::<String>()
		.parse()
		.map_err(|e| format!("yüzde-saniye hatası {s}: {e}"))?;
	Ok(h * 3_600_000 + m * 60_000 + sec_k * 1_000 + cs * 10)
}

/// ms → ASS saat dizgesi ("0:00:01.00").
fn ms_ass(ms: i64) -> String {
	let ms = ms.max(0);
	let h = ms / 3_600_000;
	let m = (ms / 60_000) % 60;
	let s = (ms / 1_000) % 60;
	let cs = (ms % 1_000) / 10;
	format!("{h}:{m:02}:{s:02}.{cs:02}")
}

/// P4.3: video künyesindeki sayısal geometriyi çıkar.
fn video_geom(h: c_int) -> Result<(usize, usize, f64, i32), String> {
	let mut w: c_int = 0;
	let mut hgt: c_int = 0;
	let mut fps: f64 = 0.0;
	let mut kareler: c_int = 0;
	let rc = unsafe {
		velnosub_abi_video_geom(h, &mut w, &mut hgt, &mut fps, &mut kareler)
	};
	if rc != 0 {
		return Err(last_error());
	}
	Ok((w as usize, hgt as usize, fps, kareler))
}

/// P4.3: BGRA kareyi tampona al (tampon-büyütmeli).
/// Çekirdeğin belge tablosu kilitsizdir; uygulamada yalnız arayüz kullanır,
/// paralel koşan testler ise belge açmadan önce bu sırayı alır.
#[cfg(test)]
fn belge_sirasi() -> std::sync::MutexGuard<'static, ()> {
	static SIRA: std::sync::Mutex<()> = std::sync::Mutex::new(());
	SIRA.lock().unwrap_or_else(|e| e.into_inner())
}

/// Testlerin kaynak dosyalarının kökü; cihazda `test-adb.sh` kopyalar. Çekirdek
/// süreçte bir kez başladığından bütün testler aynı ayar dosyasını kullanmalı.
#[cfg(test)]
fn test_koku() -> std::path::PathBuf {
	let kok = std::env::var_os("VELNOSUB_TEST_ROOT").map(std::path::PathBuf::from)
		.unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."));
	std::env::set_var("VELNOSUB_CONFIG_JSON", kok.join("src/libresrc/default_config.json"));
	kok
}

/// libass durumu iş parçacıkları arasında paylaşılamaz: arka plan çözücüsü ile
/// arayüz bu fonksiyonları sırayla kullanır.
fn ass_kilidi() -> std::sync::MutexGuard<'static, ()> {
	static KILIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
	KILIT.lock().unwrap_or_else(|e| e.into_inner())
}
unsafe fn velnosub_abi_render_open(h: c_int, gen: c_int, yuk: c_int, yol_font: *const c_char, aile_font: *const c_char) -> c_int {
	let _kilit = ass_kilidi();
	kilitsiz_render_open(h, gen, yuk, yol_font, aile_font)
}
unsafe fn velnosub_abi_render_frame(h: c_int, ms: c_int, buf: *mut u8, buflen: c_int) -> c_int {
	let _kilit = ass_kilidi();
	kilitsiz_render_frame(h, ms, buf, buflen)
}
unsafe fn velnosub_abi_render_close(h: c_int) -> c_int {
	let _kilit = ass_kilidi();
	kilitsiz_render_close(h)
}
unsafe fn velnosub_abi_render_line_metin(h: c_int, idx: c_int, metin: *const c_char, ms: c_int, buf: *mut u8, buflen: c_int) -> c_int {
	let _kilit = ass_kilidi();
	kilitsiz_render_line_metin(h, idx, metin, ms, buf, buflen)
}
unsafe fn velnosub_abi_close(h: c_int) {
	let _kilit = ass_kilidi();
	kilitsiz_close(h)
}

fn video_kare(handle: c_int, frame: c_int, width: usize, height: usize) -> Result<Vec<u8>, String> {
	let len = width.checked_mul(height).and_then(|area| area.checked_mul(4))
		.and_then(|length| c_int::try_from(length).ok())
		.filter(|&length| length > 0)
		.ok_or("Video kare boyutu geçersiz")?;
	let mut pixels = vec![0; len as usize];
	let result = unsafe { velnosub_abi_video_frame(handle, frame, pixels.as_mut_ptr(), len) };
	match result {
		result if result == len => Ok(pixels),
		..0 => Err(last_error()),
		_ => Err("Video kare boyutu çözümleme sırasında değişti".into()),
	}
}

/// BGRA bayt düzenini egui ColorImage'e bük (R/B takası, alfa doygun).
fn bgra_to_image(d: &[u8], w: usize, hgt: usize) -> egui::ColorImage {
	let mut pixels = Vec::with_capacity(w * hgt);
	for p in d.as_chunks::<4>().0 {
		pixels.push(egui::Color32::from_rgb(p[2], p[1], p[0]));
	}
	egui::ColorImage {
		size: [w, hgt],
		pixels,
		source_size: egui::Vec2::new(w as f32, hgt as f32),
	}
}

impl VideoSection {
	fn timeline(&self) -> &[i32] {
		self.external_times.as_deref().unwrap_or(&self.zamanlar)
	}

	fn keyframes(&self) -> &[i32] {
		self.external_keys.as_deref().unwrap_or(&self.ana_kareler)
	}

	/// Geçerli kareden videonun sonuna kadar oynatma penceresi: (başlangıç ms, uzunluk ms).
	/// Son karedeyse baştan başlar.
	fn tam_oynatma_penceresi(&self) -> (i64, i64) {
		let son_kare = (self.kareler - 1).max(0);
		let son = i64::from(self.kare_zamani(son_kare));
		let kare_suresi = if son_kare > 0 {
			(son - i64::from(self.kare_zamani(son_kare - 1))).max(1)
		} else {
			40
		};
		let bas = if self.frame >= son_kare { 0 } else { i64::from(self.kare_zamani(self.frame)) };
		let toplam = son + kare_suresi;
		(bas, (toplam - bas).max(200))
	}

	/// Oynatmayı başlatır: saat sıfırlanır, ilk kare çizilir, ses hattı için örnek
	/// ofseti ve adedi `ist`e yazılır (ses işi `self.video` bloğunun dışında yapılır).
	fn oynatmayi_baslat(&mut self, ist: &mut VideoIstek, bas_ms: i64, uzun_ms: i64) {
		self.oynat = true;
		self.satir_kipi = None;
		self.son_tik = Some(std::time::Instant::now());
		self.birim = 0.0;
		self.satir_bas = bas_ms;
		self.satir_uzun = uzun_ms.max(200);
		if ist.oyn_rate > 0 {
			// ses örneği ofseti + adet — v-blok dışı uygulama
			ist.oynat_d0ornek = (bas_ms * ist.oyn_rate / 1000).clamp(0, ist.oyn_toplam.max(0));
			ist.oynat_adet = (self.satir_uzun * ist.oyn_rate / 1000)
				.min((ist.oyn_toplam - ist.oynat_d0ornek).max(0));
		}
		// ilk kare = başlangıcın karesi (senkron çapa)
		let hedef = self.zamandaki_kare(bas_ms);
		self.frame = hedef;
		ist.oynat_istek = true;
	}

	/// Aegisub `PlayLine`: nerede olursa olsun, oynarken bile satırın ilk karesinden başlar.
	fn satiri_oynat(&mut self, ist: &mut VideoIstek) {
		let (bas, son) = (ist.oyn_bas, ist.oyn_son);
		self.oynatmayi_baslat(ist, bas, son - bas);
		// Satırın göründüğü ilk kare; `bas` iki karenin arasına düşebilir.
		self.frame = self.bas_karesi(bas).clamp(0, (self.kareler - 1).max(0));
		self.satir_bas = i64::from(self.kare_zamani(self.frame));
		self.satir_kipi = Some((bas, son, self.frame));
	}

	/// Oynat/duraklat tuşunun başlatması. Satır oynatılıp durduysa ve o zamandan
	/// beri başka kareye ya da satıra gidilmediyse yine yalnız satırı oynatır.
	fn kaldigi_yerden_oynat(&mut self, ist: &mut VideoIstek) {
		match self.satir_kipi {
			Some((bas, son, kare)) if kare == self.frame && (bas, son) == (ist.oyn_bas, ist.oyn_son) => {
				let simdi = i64::from(self.kare_zamani(kare));
				if kare <= self.bas_karesi(bas) || simdi >= son { return self.satiri_oynat(ist); }
				self.oynatmayi_baslat(ist, simdi, son - simdi);
				self.satir_kipi = Some((bas, son, kare));
			}
			_ => {
				let (bas, uzun) = self.tam_oynatma_penceresi();
				self.oynatmayi_baslat(ist, bas, uzun);
			}
		}
	}

	/// Video ölçeği ve en-boy oranı seçicileri. `etiketli` kapalıysa kısa
	/// etiketlerle tek satıra sığar (masaüstü video denetim satırı).
	fn olcek_secimi(&mut self, ui: &mut egui::Ui, etiketli: bool) {
		if etiketli {
			ui.label("Video ölçeği");
		}
		egui::ComboBox::from_id_salt("video-zoom").width(84.0)
			.selected_text(self.olcek_yuzdesi.map_or_else(|| "Sığdır".into(), |percent| format!("%{percent}")))
			.show_ui(ui, |choices| {
				choices.selectable_value(&mut self.olcek_yuzdesi, None, "Sığdır");
				let mut ozel = self.olcek_yuzdesi.unwrap_or(100);
				if choices.add(egui::DragValue::new(&mut ozel).range(13..=300).prefix("Özel: %").update_while_editing(false)).changed() {
					self.olcek_yuzdesi = Some(ozel);
				}
				for percent in (25..=300).step_by(25) {
					choices.selectable_value(&mut self.olcek_yuzdesi, Some(percent), format!("%{percent}"));
				}
			})
			.response
			.on_hover_text("Video ölçeği");
		if etiketli {
			ui.label("En-boy oranı");
		}
		egui::ComboBox::from_id_salt("video-aspect").width(84.0)
			.selected_text(self.preview_ratio.map_or_else(|| "Kaynak".into(), |ratio| format!("{ratio:.2}:1")))
			.show_ui(ui, |choices| {
				choices.selectable_value(&mut self.preview_ratio, None, "Kaynak");
				for (label, ratio) in [("4:3", 4.0 / 3.0), ("16:9", 16.0 / 9.0), ("2.39:1", 2.39)] {
					choices.selectable_value(&mut self.preview_ratio, Some(ratio), label);
				}
				if let Some(ratio) = self.preview_ratio.as_mut() {
					choices.add(egui::DragValue::new(ratio).range(0.25..=4.0).speed(0.01).fixed_decimals(3));
				}
			})
			.response
			.on_hover_text("En-boy oranı");
	}

	/// Aegisub'ın video altı düğmeleri: kare gezinme, oynatma, otomatik gitme,
	/// zaman kutusu, satıra göre konum ve ölçek.
	fn masaustu_denetimleri(&mut self, ui: &mut egui::Ui, compact: bool, ist: &mut VideoIstek) {
		ui.horizontal_wrapped(|ui| {
			let aralik = ui.spacing().item_spacing.x;
			ui.spacing_mut().item_spacing.x = 1.0;
			ui.spacing_mut().button_padding = egui::vec2(2.0, 1.0);
			let dugme = |ui: &mut egui::Ui, simge: &str, ipucu: &str, etkin: bool, secili: bool| {
				let yanit = ui.add_enabled(etkin, egui::Button::selectable(secili, RichText::new(simge).size(18.0)).min_size(egui::vec2(26.0, 26.0)))
					.on_hover_text(ipucu).on_disabled_hover_text(ipucu);
				yanit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, etkin, ipucu));
				yanit.clicked()
			};
			let yer = self.keyframes().partition_point(|&kare| kare < self.frame);
			let onceki = yer.checked_sub(1).map(|i| self.keyframes()[i]);
			let sonraki = self.keyframes().get(self.keyframes().partition_point(|&kare| kare <= self.frame)).copied();
			let anakarede = self.keyframes().get(yer) == Some(&self.frame);
			let mut hedef = None;
			if dugme(ui, ikon::BASA, "Önceki ana kare", onceki.is_some(), false) { hedef = onceki; }
			if dugme(ui, ikon::SOL, "Önceki kare", self.frame > 0, false) { hedef = Some(self.frame - 1); }
			// Düğmeler yerini korur; satır kaysaydı sonraki tıklama yanlış yere düşerdi.
			if self.oynat {
				if dugme(ui, ikon::PAUSE, "Durdur", true, false) {
					self.oynat = false;
					self.son_tik = None;
					ist.dur_istek = true;
				}
			} else if dugme(ui, ikon::PLAY, "Geçerli kareden videonun sonuna kadar oynat", true, false) {
				let (bas, uzun) = self.tam_oynatma_penceresi();
				self.oynatmayi_baslat(ist, bas, uzun);
			}
			if dugme(ui, ikon::SATIR_CAL, "Satırı oynat", true, false) { self.satiri_oynat(ist); }
			if dugme(ui, ikon::SAG, "Sonraki kare", self.frame + 1 < self.kareler, false) { hedef = Some(self.frame + 1); }
			if dugme(ui, ikon::SONA, "Sonraki ana kare", sonraki.is_some(), false) { hedef = sonraki; }
			if dugme(ui, ikon::BAGLI, "Seçilen satıra otomatik git", true, ayarlar::acik("Video/Subtitle Sync")) {
				if let Err(hata) = ayarlar::cevir("Video/Subtitle Sync") { ist.v_hata = Some(hata); }
			}
			if let Some(kare) = hedef { self.frame = kare; }
			ui.spacing_mut().item_spacing.x = aralik;
			// "h:mm:ss.mmm - kare"; ana karedeyken Aegisub gibi zemini boyanır.
			let ms = i64::from(self.kare_zamani(self.frame));
			let kutu = |ui: &mut egui::Ui, metin: String, vurgu: bool, ipucu: &str| {
				let gorsel = ui.visuals();
				let (zemin, yazi) = if vurgu { (gorsel.selection.bg_fill, gorsel.selection.stroke.color) } else { (gorsel.extreme_bg_color, gorsel.text_color()) };
				egui::Frame::new().fill(zemin).stroke(gorsel.widgets.noninteractive.bg_stroke).corner_radius(3)
					.inner_margin(egui::Margin::symmetric(4, 2))
					.show(ui, |ui| ui.add(egui::Label::new(RichText::new(metin).monospace().color(yazi)).extend())).response.on_hover_text(ipucu);
			};
			kutu(ui, format!("{}{} - {}", ms_ass(ms), ms % 10, self.frame), anakarede,
				if anakarede { "Zaman ve kare (ana kare)" } else { "Zaman ve kare" });
			if let Some((bas, son)) = ist.satir_araligi {
				kutu(ui, format!("{:+}ms; {:+}ms", ms - bas, ms - son), false, "Satırın başına ve sonuna uzaklık");
			}
			if !compact { self.olcek_secimi(ui, false); }
		});
	}

	fn oynatma_adimi(&mut self, ui: &egui::Ui, ist: &mut VideoIstek) {
		// P7.1: aegisub player — master saat duvar; birim = ms bekçisi;
		// kare = (satir_bas + ms)·fps/1000; satır bitince otomatik dur
		if self.oynat {
			let simdi = std::time::Instant::now();
			let dsms = self
				.son_tik
				.map_or(0.0f32, |s| {
					simdi.duration_since(s).as_secs_f32() * 1000.0
				});
			self.son_tik = Some(simdi);
			self.birim += dsms;
			let hedef_ms = self.satir_bas as f64 + self.birim as f64;
			let hedef = self.zamandaki_kare(hedef_ms as i64);
			self.frame = hedef;
			if let Some(kip) = &mut self.satir_kipi { kip.2 = hedef; }
			if self.satir_uzun > 0 && self.birim >= self.satir_uzun as f32 {
				// satır sonu — aegisub kuralı: otomatik dur (ses kesilir)
				self.oynat = false;
				self.son_tik = None;
				ist.dur_istek = true;
				// Biten satır başına döner; yeniden oynatmaya hazırdır.
				if let Some((bas, son, _)) = self.satir_kipi {
					self.frame = self.bas_karesi(bas).clamp(0, (self.kareler - 1).max(0));
					self.satir_kipi = Some((bas, son, self.frame));
				}
			} else {
				// Bir sonraki kare başladığında uyan; sabit aralık kare atlatırdı.
				let kalan = f64::from(self.kare_zamani(self.frame + 1)) - hedef_ms;
				let kalan = if kalan > 0.0 { kalan.clamp(1.0, 250.0) } else { 33.0 };
				ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(kalan / 1000.0));
			}
		}
	}

	fn kare_zamani(&self, frame: i32) -> i32 {
		self.timeline()[frame.clamp(0, self.kareler - 1) as usize]
	}

	fn zamandaki_kare(&self, ms: i64) -> i32 {
		self.timeline().partition_point(|&start| i64::from(start) <= ms).saturating_sub(1) as i32
	}

	fn en_yakin_kare_zamani(&self, ms: i64) -> i64 {
		let frame = self.zamandaki_kare(ms);
		let a = i64::from(self.kare_zamani(frame));
		let b = i64::from(self.kare_zamani(frame + 1));
		if ms.abs_diff(a) <= ms.abs_diff(b) { a } else { b }
	}

	/// Geçerli kareyi ve altyazısını arka planda ister; değişiklik yoksa iş yapmaz.
	fn iste(&mut self, alt: Option<cozucu::AltIstek>) {
		let istek = cozucu::Istek { kare: self.frame, onde: self.oynat, alt };
		if self.istenen != Some(istek) {
			self.istenen = Some(istek);
			self.cozucu.iste(istek);
		}
	}

	/// Hazır kareleri dokulara koyar; altyazı ve kare hatalarını döndürür.
	fn sonuclari_al(&mut self, ctx: &egui::Context, nesil: Option<u64>) -> (Option<Result<(), String>>, Option<String>) {
		let (mut alt_durumu, mut kare_hatasi) = (None, None);
		// Aynı anda birden çok sonuç birikmişse yalnız sonuncusu ekran kartına gider.
		let (mut resim, mut katman) = (None, None);
		while let Some(sonuc) = self.cozucu.al() {
			self.coz_ms = sonuc.sure_ms;
			match sonuc.resim {
				Some(Ok(yeni)) => resim = Some((sonuc.kare, yeni)),
				Some(Err(hata)) => kare_hatasi = Some(hata),
				None => {}
			}
			match sonuc.alt {
				Some((_, Ok(yeni))) => { katman = Some(yeni); alt_durumu = Some(Ok(())); }
				// Kapanmış önizlemeden kalan hata gösterilmez.
				Some((istek, Err(hata))) if Some(istek.nesil) == nesil => { katman = Some(None); alt_durumu = Some(Err(hata)); }
				_ => {}
			}
		}
		if let Some((kare, resim)) = resim {
			self.dok.set(resim.clone(), egui::TextureOptions::default());
			self.resim = Some((kare, resim));
		}
		if let Some(katman) = katman {
			self.alt = katman.map(|katman| {
				let doku = match self.alt.take() {
					Some((mut doku, _)) => { doku.set(katman.resim, egui::TextureOptions::default()); doku }
					None => ctx.load_texture("altyazi-katmani", katman.resim, egui::TextureOptions::default()),
				};
				(doku, katman.yer)
			});
		}
		(alt_durumu, kare_hatasi)
	}

	/// Ekrandaki kare bellekten verilir; başkası hemen çözülür.
	fn resim_al(&self, kare: i32) -> Result<std::sync::Arc<egui::ColorImage>, String> {
		if let Some((_, resim)) = self.resim.as_ref().filter(|(hazir, _)| *hazir == kare) { return Ok(resim.clone()); }
		video_kare(self.handle, kare, self.w, self.hgt).map(|bgra| bgra_to_image(&bgra, self.w, self.hgt).into())
	}
}

/// Aegi-parite hat satırı; yerles()'in ABI taze okuması doldurur.
#[derive(Clone)]
struct Row {
	id: c_int,
	// P4.8.2/5.4: line_times'ın "S1 / S2" biçimi burada bir kez ayrıştırılır
	bas: String,
	son: String,
	text: String,
	// P5.4 gece: aegisub hat-alanları (ABI line_meta okur, meta_set yazar)
	stil: String,
	oyuncu: String,
	etki: String,
	yorum: bool,
	katman: i32,
	kenarlar: [i32; 3],
}

struct FontUsage {
	family: String,
	path: String,
	bold: bool,
	italic: bool,
	status: c_int,
	/// Yazı tipinde bulunmayan karakterler.
	missing: String,
}

type ReportFont = unsafe extern "C" fn(
	*mut std::ffi::c_void, *const c_char, *const c_char, c_int, c_int, c_int, *const c_char,
);

unsafe extern "C" fn report_font(
	entries: *mut std::ffi::c_void, family: *const c_char, path: *const c_char,
	bold: c_int, italic: c_int, status: c_int, missing: *const c_char,
) {
	(*entries.cast::<Vec<FontUsage>>()).push(FontUsage {
		family: CStr::from_ptr(family).to_string_lossy().into_owned(),
		path: CStr::from_ptr(path).to_string_lossy().into_owned(),
		bold: bold != 0,
		italic: italic != 0,
		status,
		missing: CStr::from_ptr(missing).to_string_lossy().into_owned(),
	});
}

type ReadRow = unsafe extern "C" fn(
	*mut std::ffi::c_void, *const c_char, *const c_char, *const c_char,
	*const c_char, *const c_char, *const c_char, c_int, c_int, c_int, c_int, c_int, c_int,
);

unsafe extern "C" fn read_row_id(
	kimlikler: *mut std::ffi::c_void, _: *const c_char, _: *const c_char, _: *const c_char,
	_: *const c_char, _: *const c_char, _: *const c_char,
	_: c_int, _: c_int, _: c_int, _: c_int, _: c_int, id: c_int,
) {
	(*kimlikler.cast::<Vec<c_int>>()).push(id);
}

unsafe extern "C" fn read_row(
	rows: *mut std::ffi::c_void, start: *const c_char, end: *const c_char, text: *const c_char,
	style: *const c_char, actor: *const c_char, effect: *const c_char,
	comment: c_int, layer: c_int, left: c_int, right: c_int, vertical: c_int, id: c_int,
) {
	let string = |ptr| CStr::from_ptr(ptr).to_string_lossy().into_owned();
	(*rows.cast::<Vec<Row>>()).push(Row {
		id,
		bas: string(start),
		son: string(end),
		text: string(text),
		stil: string(style),
		oyuncu: string(actor),
		etki: string(effect),
		yorum: comment != 0,
		katman: layer,
		kenarlar: [left, right, vertical],
	});
}

/// P6.4: önbellek dizini (C hattıyla aynı kural: VELNOSUB_CACHE →
/// VELNOSUB_EXTDIR → boş-görece)
fn alt_onbellek_ana() -> String {
	if let Ok(cb) = std::env::var("VELNOSUB_CACHE") {
		return cb;
	}
	if let Ok(ex) = std::env::var("VELNOSUB_EXTDIR") {
		return ex;
	}
	String::new()
}

/// P4.3: açılı video kolu ve önizleme dokusu durumu.
pub struct VideoSection {
	handle: c_int,
	w: usize,
	hgt: usize,
	fps: f64,
	kareler: i32,
	zamanlar: Vec<i32>,
	ana_kareler: Vec<i32>,
	external_times: Option<Vec<i32>>,
	external_keys: Option<Vec<i32>>,
	frame: i32,
	info: String,
	cozucu: cozucu::Cozucu,
	istenen: Option<cozucu::Istek>,
	dok: egui::TextureHandle,
	/// `dok`taki karenin numarası ve pikselleri.
	resim: Option<(i32, std::sync::Arc<egui::ColorImage>)>,
	/// Altyazı katmanı ve videodaki yeri (0..1).
	alt: Option<(egui::TextureHandle, egui::Rect)>,
	olcek_yuzdesi: Option<u16>,
	preview_ratio: Option<f32>,
	// P6.4: medya yolu ve içindeki metin altyazı akışı sayısı;
	// oynatma çiftes (kare-timer) + birim kare biriktirici
	yol: String,
	altyazi_akisi: usize,
	oynat: bool,
	son_tik: Option<std::time::Instant>,
	// P7.1 aegisub player mantığı: birim = ms bekçisi (satır penceresi boyunca)
	birim: f32,
	// P7.1: oynat penceresi (ms) — satır başı + uzunluk; başlangıç karesi cb
	satir_bas: i64,
	satir_uzun: i64,
	/// Yalnız satır oynatılıyor(du): satırın başı, sonu ve en son gösterilen kare.
	satir_kipi: Option<(i64, i64, i32)>,
	// P6.5: son kare-decode süresi — cihazhızı kanıtlanır (ms/kare)
	coz_ms: u32,
}

/// P4.6 dilim 2: ASS önizleme kolu — altyazı kolu başına libass şartı,
/// kare zamanı tabloyu/video fps ile çevrilir; deposit egui saydam dokusu
/// olur (C kompoziti artık dizgi alfa tutuyor).
pub struct Oniz {
	h: c_int,
	gen: usize,
	yuk: usize,
	acik: bool,
	denendi: bool,
	/// Her açılışta artar; eski içerikle çizilen katman böyle ayırt edilir.
	nesil: u64,
	/// Yazarken son değişikliğin anı; kısa bir duraklamada önizleme yenilenir.
	eskidi: Option<std::time::Instant>,
	hata: Option<String>,
}

impl Default for Oniz {
	fn default() -> Self {
		Self { h: -1, gen: 0, yuk: 0, acik: false, denendi: false, nesil: 0, eskidi: None, hata: None }
	}
}

/// Typesetting aracı — Task 10 çekirdeği; clip/vektör Task 11.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arac {
	Tasi,
	Olcek,
	ZDondur,
	Clip,
	Vektor,
	XY,
	Perspektif,
}

struct Surukleme {
	bas_pointer: egui::Pos2,
	pivot: egui::Pos2,
	bas_pos_ass: (f64, f64),
	bas_fscx: f64,
	bas_fscy: f64,
	bas_frz: f64,
	bas_metin: String,
}

/// Seçili satırın video üzerindeki typesetting durumu.
struct Typeset {
	satir: usize,
	arac: Arac,
	metin: String,
	script_w: i32,
	script_h: i32,
	// render_line önbelleği
	son_satir: usize,
	son_ms: i32,
	son_metin: String,
	tampon: Vec<u8>,
	dok: Option<egui::TextureHandle>,
	// doku pikseli cinsinden alfa sınırı
	bbox: Option<egui::Rect>,
	surukleme: Option<Surukleme>,
	// sürükleme sırasındaki egui önizleme dönüşümü
	oniz_ofs: egui::Vec2,
	oniz_olcek: f32,
	oniz_aci: f32,
	// clip / vektör / XY geçici önizleme metni
	gecici: Option<String>,
	clip: Option<(f64, f64, f64, f64)>,
	clip_hazir: bool,
	iclip: bool,
	clip_surukle: Option<usize>,
	vektor: Option<Vec<(f64, f64)>>,
	vektor_hazir: bool,
	vektor_surukle: Option<usize>,
	vektor_kip: VektorKip,
	/// Serbest çizimin betik koordinatındaki noktaları.
	serbest: Vec<(f64, f64)>,
	tasi_uc: Option<TasiUc>,
	/// Ölçek tutamacı: `None` köşe (iki eksen), `true` yalnız x, `false` yalnız y.
	olcek_eksen: Option<bool>,
	frx: f64,
	fry: f64,
	xy_hazir: bool,
	perspective: Option<PerspectiveEdit>,
	xy_surukle: Option<(egui::Pos2, f64, f64)>,
	hata: Option<String>,
}

impl Typeset {
	fn yeni(satir: usize, metin: String, script_w: i32, script_h: i32) -> Self {
		Self {
			satir,
			arac: Arac::Tasi,
			metin,
			script_w: script_w.max(1),
			script_h: script_h.max(1),
			son_satir: usize::MAX,
			son_ms: i32::MIN,
			son_metin: String::new(),
			tampon: Vec::new(),
			dok: None,
			bbox: None,
			surukleme: None,
			oniz_ofs: egui::Vec2::ZERO,
			oniz_olcek: 1.0,
			oniz_aci: 0.0,
			gecici: None,
			clip: None,
			clip_hazir: false,
			iclip: false,
			clip_surukle: None,
			vektor: None,
			vektor_hazir: false,
			vektor_surukle: None,
			vektor_kip: VektorKip::default(),
			serbest: Vec::new(),
			tasi_uc: None,
			olcek_eksen: None,
			frx: 0.0,
			fry: 0.0,
			xy_hazir: false,
			perspective: None,
			xy_surukle: None,
			hata: None,
		}
	}

	fn oniz_sifirla(&mut self) {
		self.surukleme = None;
		self.oniz_ofs = egui::Vec2::ZERO;
		self.oniz_olcek = 1.0;
		self.oniz_aci = 0.0;
		self.gecici = None;
	}

	fn arac_sec(&mut self, a: Arac) {
		self.arac = a;
		self.clip_hazir = false;
		self.vektor_hazir = false;
		self.xy_hazir = false;
		self.clip_surukle = None;
		self.vektor_surukle = None;
		self.xy_surukle = None;
		self.serbest.clear();
		self.tasi_uc = None;
		// Yarım kalan sürükleme satırdan yeniden okunur.
		if self.perspective.as_ref().is_some_and(|edit| edit.drag.is_some()) { self.perspective = None; }
		self.hata = None;
		self.oniz_sifirla();
	}
}

/// Etiket değerindeki sonlu sayıları sırayla çöz (`\pos(10,20)` gibi).
fn sayilar_al(deger: &str) -> Vec<f64> {
	deger
		.split(|c: char| c == ',' || c == '(' || c == ')' || c.is_whitespace())
		.filter_map(|s| s.parse::<f64>().ok())
		.filter(|v| v.is_finite())
		.collect()
}

/// Dereceyi (-180, 180] aralığına indir.
fn aci_derece(v: f64) -> f64 {
	let mut a = (v + 180.0).rem_euclid(360.0) - 180.0;
	if a == -180.0 {
		a = 180.0;
	}
	a
}

/// Ekran noktasını `pivot` çevresinde ölçekle/döndür, sonra kaydır.
fn ts_donusum(
	p: egui::Pos2,
	pivot: egui::Pos2,
	olcek: f32,
	aci: f32,
	ofs: egui::Vec2,
) -> egui::Pos2 {
	let v = p - pivot;
	let (s, c) = aci.sin_cos();
	pivot + egui::vec2(v.x * c - v.y * s, v.x * s + v.y * c) * olcek + ofs
}

/// Kare dokusunda alfa > 4 olan en küçük dikdörtgen (piksel).
fn alfa_bbox(d: &[u8], gen: usize, yuk: usize, esik: u8) -> Option<egui::Rect> {
	let mut alan: Option<[usize; 4]> = None;
	for (y, satir) in d.chunks_exact((gen * 4).max(4)).take(yuk).enumerate() {
		let pikseller = satir.as_chunks::<4>().0;
		let Some(sol) = pikseller.iter().position(|p| p[3] > esik) else { continue };
		let sag = pikseller.iter().rposition(|p| p[3] > esik).unwrap_or(sol) + 1;
		alan = Some(alan.map_or([sol, y, sag, y + 1], |[x0, y0, x1, _]| [x0.min(sol), y0, x1.max(sag), y + 1]));
	}
	alan.map(|[x0, y0, x1, y1]| egui::Rect::from_min_max(egui::pos2(x0 as f32, y0 as f32), egui::pos2(x1 as f32, y1 as f32)))
}

/// ASS hizasına göre çizilmiş satırın çapa noktası.
fn hiza_ankraj(bb: egui::Rect, hiza: i32) -> egui::Pos2 {
	let h = if (1..=9).contains(&hiza) { hiza } else { 2 };
	let x = match (h - 1) % 3 {
		0 => bb.left(),
		1 => bb.center().x,
		_ => bb.right(),
	};
	let y = match (h - 1) / 3 {
		0 => bb.bottom(),
		1 => bb.center().y,
		_ => bb.top(),
	};
	egui::pos2(x, y)
}

/// Kenar tutamacının kutudan uzaklığı; kısa satırlarda köşelerin altında kalmasın.
const KENAR_PAYI: f32 = 18.0;

/// Tek eksende ölçekleyen kenar tutamaçları: (yatay mı, yer). Çapanın
/// üstüne düşen kenar ölçeklenemeyeceği için atlanır.
fn olcek_kenarlari(bb: egui::Rect, pivot: egui::Pos2) -> Vec<(bool, egui::Pos2)> {
	let bb = bb.expand(KENAR_PAYI);
	[(true, bb.left_center()), (true, bb.right_center()), (false, bb.center_top()), (false, bb.center_bottom())].into_iter()
		.filter(|(yatay, p)| if *yatay { (p.x - pivot.x).abs() > KENAR_PAYI + 8.0 } else { (p.y - pivot.y).abs() > KENAR_PAYI + 8.0 })
		.collect()
}

/// Döndürme tutamacı: çizim kutusunun üst ortasından yukarı doğru.
fn dondur_tutamac(bb: egui::Rect, aci: f32) -> egui::Pos2 {
	let tc = egui::pos2(bb.center().x, bb.top());
	let up = egui::vec2(0.0, -30.0);
	let (s, c) = aci.sin_cos();
	tc + egui::vec2(up.x * c - up.y * s, up.x * s + up.y * c)
}

/// Mevcut dikdörtgen clip'i oku. Vektör/bozuk clip `Err` döner.
/// (sol, üst, sağ, alt) dikdörtgeni ve `iclip` (ters) olup olmadığı.
type ClipDik = ((f64, f64, f64, f64), bool);

fn clip_dik_oku(metin: &str) -> Result<Option<ClipDik>, ()> {
	let (ad, ham) = if let Some(v) = ass_tags::etiket_al(metin, "clip") {
		("clip", v)
	} else if let Some(v) = ass_tags::etiket_al(metin, "iclip") {
		("iclip", v)
	} else {
		return Ok(None);
	};
	if ham.bytes().any(|ch| ch.is_ascii_alphabetic()) {
		return Err(());
	}
	let s = sayilar_al(&ham);
	if s.len() != 4 {
		return Err(());
	}
	let x1 = s[0].min(s[2]);
	let y1 = s[1].min(s[3]);
	let x2 = s[0].max(s[2]);
	let y2 = s[1].max(s[3]);
	Ok(Some(((x1, y1, x2, y2), ad == "iclip")))
}

/// Dikdörtgen clip yaz; eski clip/iclip etiketlerini değiştirir.
fn clip_dik_yaz(metin: &str, r: (f64, f64, f64, f64), iclip: bool) -> String {
	let m = ass_tags::etiket_sil(metin, "clip");
	let m = ass_tags::etiket_sil(&m, "iclip");
	ass_tags::etiket_yaz(
		&m,
		if iclip { "iclip" } else { "clip" },
		&format!("({:.1},{:.1},{:.1},{:.1})", r.0, r.1, r.2, r.3),
	)
}

/// Vektör clip yaz; eski clip/iclip etiketlerini değiştirir.
fn clip_vektor_yaz(
	metin: &str,
	noktalar: &[(f64, f64)],
	iclip: bool,
) -> String {
	let source_tag = if ass_tags::etiket_al(metin, "iclip").is_some() { "iclip" } else { "clip" };
	if ass_tags::complex_clip(metin, source_tag) {
		return ass_tags::vektor_yaz(metin, source_tag, noktalar, true);
	}
	let m = ass_tags::etiket_sil(metin, "clip");
	let m = ass_tags::etiket_sil(&m, "iclip");
	ass_tags::vektor_yaz(
		&m,
		if iclip { "iclip" } else { "clip" },
		noktalar,
		true,
	)
}

/// Mevcut vektör clip noktalarını oku.
fn clip_vektor_oku(metin: &str) -> Option<(Vec<(f64, f64)>, bool)> {
	for ad in ["clip", "iclip"] {
		if let Some(mut p) = ass_tags::vektor_noktalari(metin, ad) {
			// `vektor_yaz(kapali=true)` ilk noktaya dönen kapanışı ekler;
			// düzenleme listesinde bu yinelenen noktayı göstermeyiz.
			if !ass_tags::complex_clip(metin, ad) && p.len() > 1 && p.first() == p.last() {
				p.pop();
			}
			if !p.is_empty() {
				return Some((p, ad == "iclip"));
			}
		}
	}
	None
}

/// XY perspektif etiketlerini yaz; mevcut `\frx/\fry` yerinde güncellenir.
fn xy_yaz(metin: &str, frx: f64, fry: f64) -> String {
	let m = ass_tags::etiket_yaz(metin, "frx", &format!("{:.1}", aci_derece(frx)));
	ass_tags::etiket_yaz(&m, "fry", &format!("{:.1}", aci_derece(fry)))
}

/// Noktanın doğru parçasına ekran mesafesi (nokta ekleme isabeti).
fn kenar_mesafe(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
	let ab = b - a;
	let l2 = ab.length_sq();
	if l2 <= 1e-6 {
		return (p - a).length();
	}
	let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
	(p - (a + ab * t)).length()
}


/// Ses çizim modu — Aegisub "Ses → Spektrum" geçişi.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SesMod {
	Dalga,
	Spektrum,
}

/// P4.4: açılı ses kolu + görünür aralık dalga/spektrum durumu.
pub struct AudioSection {
	handle: c_int,
	path: String,
	// Gerçek künye: `audio_info` dizgesinden çözülür (yoksa 48000/2).
	rate: c_int,
	ch: c_int,
	toplam: i64,
	info: String,
	ses_durum: String,
	oynatma_denendi: bool,
	konum: i64,
	// Görünür aralık (örnek) ve imleç/seçim.
	d0: i64,
	adet: i64,
	imlec: i64,
	secim: Option<(i64, i64)>,
	mod_: SesMod,
	takip: bool,
	// Spektrum önbelleği: (d0, adet, sütun, satır) anahtarı + doku.
	spek: Option<Vec<u8>>,
	spek_anahtar: Option<(i64, i64, i32, i32, u32)>,
	spek_doku: Option<egui::TextureHandle>,
	spek_hata: Option<String>,
	// Dalga gövdesinde seçim sürüklemesinin çıpası (örnek).
	surukleme: Option<i64>,
	// Satır başı/sonu tutamaçlarının sürükleme sırasındaki geçici konumu.
	tut_bas: Option<i64>,
	tut_son: Option<i64>,
	/// Masaüstü: işlenmeyi bekleyen satır sınırları ve görüntü durumu.
	zaman: crate::audio_timing::Zamanlama,
	gosterge: ses::Gosterge,
}

fn audio_peaks_cek(
	h: c_int,
	d0: i64,
	adet: i64,
	kovalar: c_int,
) -> Result<(Vec<i16>, Vec<i16>), String> {
	let k = kovalar.clamp(1, 2048);
	let mut minv = vec![0i16; k as usize];
	let mut maxv = vec![0i16; k as usize];
	if adet <= 0 {
		return Ok((minv, maxv));
	}
	let rc = unsafe {
		velnosub_abi_audio_peaks(
			h, d0, adet, k, minv.as_mut_ptr(), maxv.as_mut_ptr(),
		)
	};
	if rc != 0 {
		return Err(last_error());
	}
	Ok((minv, maxv))
}

/// Örnek → ms (görünür aralık/oynatma konumu).
fn ornek_ms(ornek: i64, rate: i32) -> i64 {
	if rate <= 0 {
		return 0;
	}
	((ornek as i128 * 1000) / rate as i128) as i64
}

/// ms → örnek.
fn ms_ornek(ms: i64, rate: i32) -> i64 {
	if rate <= 0 {
		return 0;
	}
	((ms as i128 * rate as i128) / 1000) as i64
}

fn ses_gorunum(a: &AudioSection, gen: f32) -> crate::audio_timing::Gorunum {
	crate::audio_timing::Gorunum { d0: a.d0, adet: a.adet, gen }
}

fn ses_gorunum_uygula(a: &mut AudioSection, g: crate::audio_timing::Gorunum) {
	a.d0 = g.d0;
	a.adet = g.adet;
}

/// Görünür aralık için 512 kovalı dalga çiz.
fn ses_dalga_ciz(
	painter: &egui::Painter,
	a: &AudioSection,
	dik: egui::Rect,
	_g: &crate::audio_timing::Gorunum,
) {
	let (minv, maxv) = match audio_peaks_cek(a.handle, a.d0, a.adet, 512) {
		Ok(v) => v,
		Err(_) => {
			painter.text(
				dik.center(),
				egui::Align2::CENTER_CENTER,
				"dalga okunamadı",
				egui::FontId::proportional(12.0),
				egui::Color32::from_rgb(220, 120, 90),
			);
			return;
		}
	};
	let orta = dik.center().y;
	let yarim = dik.height() * 0.5 - 2.0;
	let buyut = paneller::dikey_oran();
	let boy = |deger: i16| yarim * (f32::from(deger) / 32768.0 * buyut).clamp(-1.0, 1.0);
	painter.line_segment(
		[egui::pos2(dik.left(), orta), egui::pos2(dik.right(), orta)],
		egui::Stroke::new(1.0, egui::Color32::from_gray(60)),
	);
	let adim = dik.width() / minv.len().max(1) as f32;
	let kalem = egui::Stroke::new(1.0, egui::Color32::from_rgb(90, 180, 250));
	for k in 0..minv.len() {
		let x = dik.left() + adim * (k as f32 + 0.5);
		let ymin = orta - boy(maxv[k]);
		let ymax = orta - boy(minv[k]);
		painter.line_segment([egui::pos2(x, ymin), egui::pos2(x, ymax)], kalem);
	}
}

/// Görünür aralık spektrumunu önbellekten hazırla; `(d0, adet, cols, rows)`
/// değişmedikçe ABI yeniden çağrılmaz. Hata durumunda dalga çizimine düşülür.
fn ses_spek_hazirla(
	ctx: &egui::Context,
	a: &mut AudioSection,
	cols: i32,
	rows: i32,
) -> bool {
	let cols = cols.clamp(1, 192);
	let rows = rows.clamp(1, 256);
	// Değerler dB'dir (80 dB = 255); büyütme sabit bir kaymaya döner.
	let kayma = 20.0 * paneller::dikey_oran().log10() / 80.0;
	let anahtar = (a.d0, a.adet, cols, rows, kayma.to_bits());
	if a.spek_anahtar == Some(anahtar) {
		return a.spek_doku.is_some();
	}
	let gecerli = a.d0 >= 0
		&& a.adet > 0
		&& a.d0.saturating_add(a.adet) <= a.toplam;
	if !gecerli {
		a.spek = None;
		a.spek_doku = None;
		a.spek_anahtar = Some(anahtar);
		a.spek_hata = Some("görünür aralık ses sınırları dışında".into());
		return false;
	}
	let mut ham = vec![0u8; cols as usize * rows as usize];
	let rc = unsafe {
		velnosub_abi_audio_spectrum(
			a.handle,
			a.d0,
			a.adet,
			cols,
			rows,
			ham.as_mut_ptr(),
		)
	};
	if rc != 0 {
		a.spek = None;
		a.spek_doku = None;
		a.spek_anahtar = Some(anahtar);
		a.spek_hata = Some(last_error());
		return false;
	}
	let mut pikseller = vec![egui::Color32::BLACK; ham.len()];
	for col in 0..cols as usize {
		for row in 0..rows as usize {
			let v = (ham[col * rows as usize + row] as f32 / 255.0 + kayma).clamp(0.0, 1.0);
			// satır 0 = düşük frekans; görüntüde alta yerleşir (dikey çevir).
			let pik = egui::Color32::from_rgb(
				(255.0 * v).round() as u8,
				(255.0 * v * v).round() as u8,
				(30.0 + 90.0 * (1.0 - v)).round() as u8,
			);
			pikseller[(rows as usize - 1 - row) * cols as usize + col] = pik;
		}
	}
	let img = egui::ColorImage::new([cols as usize, rows as usize], pikseller);
	let ad = format!("ses-spek-{}-{}-{}-{}", a.d0, a.adet, cols, rows);
	a.spek_doku = Some(ctx.load_texture(ad, img, egui::TextureOptions::LINEAR));
	a.spek = Some(ham);
	a.spek_anahtar = Some(anahtar);
	a.spek_hata = None;
	true
}

/// P4.5: ABI stil dizgesinin ayrıştırılmış bir stil satırı.
#[derive(Clone)]
pub struct StyleRow {
	name: String,
	font: String,
	size: f64,
	primary: String,
	secondary: String,
	outline: String,
	shadow: String,
	flags: String,
	alignment: i32,
	margins: String,
	encoding: i32,
	scale: String,
	edge: String,
}

/// ABI stil dizgesini büyüt- yeniden-dene kuralıyla oku (line_text örneği).
fn style_of(h: c_int, idx: c_int) -> Result<String, String> {
	let mut len = 384usize;
	loop {
		let mut buf = vec![0u8; len];
		let n = unsafe {
			velnosub_abi_style_of(
				h, idx,
				buf.as_mut_ptr() as *mut c_char,
				buf.len() as c_int,
			)
		};
		if n < 0 {
			return Err(last_error());
		}
		if (n as usize) < len.saturating_sub(1) {
			buf.truncate(n as usize);
			return Ok(String::from_utf8_lossy(&buf).into_owned());
		}
		len *= 2;
	}
}

/// P4.5 devam: mevcut dizgeyi al, seçili hücreleri değiştir, ABI'ye yaz —
/// ABI tüm alanları çözmeyen herhangi bir hücreyi reddeder (yarım durum yok)
/// P8.1: StyleRow → 13 hücreli stil dizgesi (style_write biçimi)
fn stil_hucreleri(s: &StyleRow) -> Vec<String> {
	vec![
		s.name.clone(),
		s.font.clone(),
		format!("{}", s.size),
		s.primary.clone(),
		s.secondary.clone(),
		s.outline.clone(),
		s.shadow.clone(),
		s.flags.clone(),
		s.alignment.to_string(),
		s.margins.clone(),
		s.encoding.to_string(),
		s.scale.clone(),
		s.edge.clone(),
	]
}

/// P8.1: ASS hizalama kodu → okunur ad (1-3 alt, 4-6 orta, 7-9 üst)
fn hiza_ad(n: i32) -> &'static str {
	match n {
		1 => "1 sol-alt",
		2 => "2 orta-alt",
		3 => "3 sağ-alt",
		4 => "4 sol-orta",
		5 => "5 orta-orta",
		6 => "6 sağ-orta",
		7 => "7 sol-üst",
		8 => "8 orta-üst",
		9 => "9 sağ-üst",
		_ => "—",
	}
}

fn stil_yaz(
	h: c_int,
	idx: c_int,
	degistir: impl FnOnce(&mut Vec<String>),
) -> Result<(), String> {
	let t = style_of(h, idx)?;
	let mut hucre: Vec<String> = t.split('|').map(|s| s.to_string()).collect();
	if hucre.len() != 13 {
		return Err(format!("stil dizgesi 13 hücre değil: {}", hucre.len()));
	}
	degistir(&mut hucre);
	let metin = hucre.join("|");
	let c = CString::new(metin).map_err(|e| format!("dizge kodlanamadı: {e}"))?;
	let rc = unsafe { velnosub_abi_style_write(h, idx, c.as_ptr()) };
	if rc != 0 {
		return Err(last_error());
	}
	Ok(())
}

/// ASS stil rengi "&HAABBGGRR" → egui Color32 (alpha tersinde)
fn ass_to_color32(s: &str) -> Option<egui::Color32> {
	let t = s.trim().trim_start_matches('&').trim_end_matches('&').trim();
	let t = t.strip_prefix('H').or_else(|| t.strip_prefix('h'))?;
	if t.len() < 8 {
		return None;
	}
	let aa = u8::from_str_radix(&t[0..2], 16).ok()?;
	let bb = u8::from_str_radix(&t[2..4], 16).ok()?;
	let gg = u8::from_str_radix(&t[4..6], 16).ok()?;
	let rr = u8::from_str_radix(&t[6..8], 16).ok()?;
	Some(egui::Color32::from_rgba_unmultiplied(rr, gg, bb, 255 - aa))
}

/// egui Color32 → ASS stil dizgesi
fn color32_to_ass(c: egui::Color32) -> String {
	format!(
		"&H{:02X}{:02X}{:02X}{:02X}",
		255 - c.a(), c.b(), c.g(), c.r()
	)
}

/// Dialog alan dizgesini ABI'den oku (izadorlama büyüt-vekik kuralı).
fn dialog_ctl(h: c_int, idx: c_int) -> Result<String, String> {
	let mut len = 384usize;
	loop {
		let mut buf = vec![0u8; len];
		let n = unsafe {
			velnosub_abi_dialog_ctl(
				h, idx,
				buf.as_mut_ptr() as *mut c_char,
				buf.len() as c_int,
			)
		};
		if n < 0 {
			return Err(last_error());
		}
		if (n as usize) < len.saturating_sub(1) {
			buf.truncate(n as usize);
			return Ok(String::from_utf8_lossy(&buf).into_owned());
		}
		len *= 2;
	}
}

/// P4.5 III: dinamik form satırı (ABI alan dizgesinden ayrıştırılmış).
struct AlanRow {
	sinif: String,
	ad: String,
	baslik: String,
	deger: String,
	ogeler: Vec<String>,
	alt: f64,
	ust: f64,
}

/// Açılı makro-form kolu: tanım + SATIR AYRIŞTIRMA zapşı.
struct DialogSection {
	handle: c_int,
	alanlar: Vec<AlanRow>,
	dugmeler: Vec<String>,
}

struct MacroForm {
	token: c_int,
	name: String,
	dialog: DialogSection,
}

fn dialog_ayikla(t: &str) -> Option<AlanRow> {
	let p: Vec<&str> = t.split('|').collect();
	if p.len() < 4 {
		return None;
	}
	let sinif = p[0].to_string();
	let (alt, ust) = if (sinif == "intedit" || sinif == "floatedit") && p.len() >= 5 {
		let v: Vec<&str> = p[4].split(',').collect();
		if v.len() == 2 {
			(v[0].parse().unwrap_or(0.0), v[1].parse().unwrap_or(0.0))
		} else {
			(0.0, 0.0)
		}
	} else {
		(0.0, 0.0)
	};
	let ogeler = if sinif == "dropdown" && p.len() >= 5 {
		p[4].split(';').map(|s| s.to_string()).collect()
	} else {
		Vec::new()
	};
	Some(AlanRow {
		sinif,
		ad: p[1].into(),
		baslik: p[2].into(),
		deger: p[3].into(),
		ogeler,
		alt,
		ust,
	})
}

fn load_dialog(yolu: &str) -> Result<DialogSection, String> {
	let metin =
		std::fs::read_to_string(yolu).map_err(|e| format!("spec okunamadı: {e}"))?;
	let c = CString::new(metin).map_err(|e| format!("spec kodlanamadı: {e}"))?;
	let handle = unsafe { velnosub_abi_dialog_open(c.as_ptr()) };
	if handle < 0 {
		return Err(last_error());
	}
	dialog_model(handle)
}

fn dialog_model(dh: c_int) -> Result<DialogSection, String> {
	let n = unsafe { velnosub_abi_dialog_count(dh) };
	if n <= 0 {
		let e = last_error();
		unsafe { velnosub_abi_dialog_close(dh) };
		return Err(e);
	}
	let bn = unsafe { velnosub_abi_dialog_btncount(dh) };
	let mut alanlar = Vec::new();
	for i in 0..n {
		match dialog_ctl(dh, i) {
			Ok(t) => {
				if let Some(row) = dialog_ayikla(&t) {
					alanlar.push(row);
				}
			}
			Err(e) => {
				unsafe { velnosub_abi_dialog_close(dh) };
				return Err(e);
			}
		}
	}
	let mut dugmeler = Vec::new();
	for i in 0..bn.max(0) {
		let oku = |h: c_int, idx: c_int| -> Result<String, String> {
			let mut buf = vec![0u8; 96];
			let n2 = unsafe {
				velnosub_abi_dialog_button(
					h, idx,
					buf.as_mut_ptr() as *mut c_char,
					buf.len() as c_int,
				)
			};
			if n2 < 0 {
				return Err(last_error());
			}
			buf.truncate((n2 as usize).min(95));
			Ok(String::from_utf8_lossy(&buf).into_owned())
		};
		match oku(dh, i) {
			Ok(t) => dugmeler.push(t),
			Err(e) => {
				unsafe { velnosub_abi_dialog_close(dh) };
				return Err(e);
			}
		}
	}
	Ok(DialogSection {
		handle: dh,
		alanlar,
		dugmeler,
	})
}

/// P4.2 uygulama durumu: tek açık tutamaç + satır önbelleği.
/// P5.5: dosya seçici — SAF'siz read_dir tarayıcı; READ_EXTERNAL_STORAGE ile
/// /sdcard ağacı okunur (izin smoke.sh `pm grant` ile verilir). İçerik:
/// dizin gezinti + uzantı süzgeci + tek-dokunuş seçim + AÇ onayı.
#[derive(Clone, Copy, PartialEq)]
enum SecimTur {
	Timecodes,
	Keyframes,
	DictionaryRules,
	DictionaryWords,
	Altyazi,
	Video,
	Ses,
	Lua,
	Font,
	/// Stillerinin içe aktarılacağı altyazı.
	StilBetigi,
	/// Altyazıya gömülecek grafik.
	Ek,
	/// ASSDraw penceresinin arka plan resmi.
	CizimArka,
	/// MyThes eşanlamlılar sözlüğü.
	EsAnlam,
}

#[derive(Clone)]
struct Tarayici {
	acik: bool,
	tur: SecimTur,
	yol: std::path::PathBuf,
	secili: Option<String>,
	hata: Option<String>,
}

impl Tarayici {
	fn yeni() -> Self {
		Self {
			acik: false,
			tur: SecimTur::Altyazi,
			yol: std::path::PathBuf::from("/storage/emulated/0"),
			secili: None,
			hata: None,
		}
	}

	fn uzantilar(&self) -> &'static [&'static str] {
		match self.tur {
			SecimTur::Timecodes | SecimTur::Keyframes => &["txt", "v1", "v2"],
			SecimTur::DictionaryRules => &["aff"],
			SecimTur::DictionaryWords => &["dic"],
			SecimTur::EsAnlam => &["dat"],
			SecimTur::Altyazi => &["ass", "ssa", "srt", "txt", "sub", "mkv", "mka", "mks"],
			SecimTur::StilBetigi => &["ass", "ssa"],
			SecimTur::Ek => &["bmp", "gif", "ico", "jpg", "jpeg", "png", "svg", "wmf"],
			SecimTur::Video => &[
				"mkv", "mp4", "webm", "avi", "mov", "m4v", "ts", "m2ts", "mts",
				"mpg", "mpeg", "wmv", "flv", "ogv", "vob", "3gp",
			],
			SecimTur::Lua => &["lua", "moon"],
			SecimTur::CizimArka => &["png", "jpg", "jpeg", "bmp"],
			SecimTur::Font => &["ttf", "ttc", "otf"],
			SecimTur::Ses => &["mp3", "m4a", "aac", "flac", "opus", "ogg", "wav", "mka", "wv"],
		}
	}
}

#[derive(Clone)]
enum PendingDocumentAction {
	Open(String),
	New,
	#[cfg(any(windows, target_os = "android"))]
	Close,
}

#[cfg(target_os = "android")]
static DOCUMENT_UI: std::sync::Mutex<Option<egui::Context>> = std::sync::Mutex::new(None);

#[cfg(target_os = "android")]
pub(crate) fn belge_arayuzunu_uyandir() { wake_document_ui(); }

#[cfg(target_os = "android")]
extern "C" fn wake_document_ui() {
	if let Ok(context) = DOCUMENT_UI.lock() {
		if let Some(context) = context.as_ref() {
			context.request_repaint();
		}
	}
}

#[cfg(target_os = "android")]
struct MacroExport {
	path: std::path::PathBuf,
	document: Option<c_int>,
	name: String,
}

#[cfg(target_os = "android")]
impl Drop for MacroExport {
	fn drop(&mut self) {
		if let Some(document) = self.document.take() {
			unsafe { velnosub_abi_close(document) };
		}
		GridApp::remove_saf_stage(&self.path);
	}
}

/// `DocumentActivity`nin seçilen belgeden önbelleğe aldığı kopya mı?
fn android_kopyasi(yol: &str) -> bool {
	std::path::Path::new(yol).parent().and_then(|klasor| klasor.file_name())
		.is_some_and(|ad| ad.to_string_lossy().starts_with("velnosub-import-"))
}

#[cfg(target_os = "android")]
enum AndroidBelge {
	LuaModule,
	MacroOpen,
	MacroSave(MacroExport),
	Ac(SecimTur),
	Kaydet(std::path::PathBuf, bool),
}

#[cfg(target_os = "android")]
extern "C" {
	fn velnosub_abi_document_pick(
		vm: *mut std::ffi::c_void, activity: *mut std::ffi::c_void,
		kind: c_int, path: *const c_char, title: *const c_char,
	) -> c_int;
	fn velnosub_abi_document_poll(path: *mut c_char, len: usize) -> c_int;
	fn velnosub_abi_document_take_close() -> c_int;
	fn velnosub_abi_document_set_wake(wake: Option<extern "C" fn()>);
	fn velnosub_abi_appearance(out: *mut u32);
}

struct PendingVideo {
	cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
	result: std::sync::mpsc::Receiver<Result<ReadyVideo, String>>,
}

struct ReadyVideo {
	opened: OpenedVideo,
	path: String,
	first_frame: egui::ColorImage,
}

/// Material 3 Expressive belirsiz kipte iki parçanın `(kuyruk, baş)` oranları.
/// 1750 ms'lik döngü; süreler Compose `ProgressIndicator.kt` sabitleri.
fn m3_belirsiz_parcalar(zaman: f32) -> [(f32, f32); 2] {
	let ms = (zaman * 1000.0).rem_euclid(1750.0);
	let oran = |gecikme: f32, sure: f32| m3_hizlanan(((ms - gecikme) / sure).clamp(0.0, 1.0));
	[(oran(250.0, 1000.0), oran(0.0, 1000.0)), (oran(900.0, 850.0), oran(650.0, 850.0))]
}

/// Kesin kipte dalga yalnız %10 ile %95 arasında vardır.
fn m3_dalga_var(oran: f32) -> bool {
	oran > 0.10 && oran < 0.95
}

/// M3 "emphasized accelerate" eğrisi: cubic-bezier(0.3, 0, 0.8, 0.15).
fn m3_hizlanan(t: f32) -> f32 {
	m3_bezier(t, 0.3, 0.0, 0.8, 0.15)
}

/// M3 "standard" eğrisi: cubic-bezier(0.2, 0, 0, 1).
fn m3_standart(t: f32) -> f32 {
	m3_bezier(t, 0.2, 0.0, 0.0, 1.0)
}

fn m3_bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
	if t <= 0.0 || t >= 1.0 {
		return t.clamp(0.0, 1.0);
	}
	let egri = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
	let (mut alt, mut ust) = (0.0_f32, 1.0_f32);
	for _ in 0..24 {
		let orta = (alt + ust) * 0.5;
		if egri(orta, x1, x2) < t { alt = orta } else { ust = orta }
	}
	egri((alt + ust) * 0.5, y1, y2)
}

/// Material 3 (expressive) dalgalı doğrusal ilerleme göstergesi.
/// Ölçüler Compose material3 `LinearWavyProgressIndicator` değerleridir.
/// `ilerleme`: `Some(0..=1)` kesin ilerleme, `None` belirsiz (iki kayan parça).
/// M3'te iz "secondary container" rengindedir; egui'de o renk olmadığından
/// birincil rengin soluk hali kullanılır.
/// `zemin`: izi opak karıştırmak için üzerinde durduğu yüzey rengi.
fn m3_dalgali_ilerleme(ui: &mut egui::Ui, genislik: f32, ilerleme: Option<f32>, zemin: egui::Color32) {
	const YUKSEKLIK: f32 = 10.0;
	const KALINLIK: f32 = 4.0;
	const GENLIK: f32 = 3.0;
	const BOSLUK: f32 = 4.0;

	let (rect, yanit) = ui.allocate_exact_size(egui::vec2(genislik, YUKSEKLIK), egui::Sense::hover());
	let painter = ui.painter_at(rect);
	let renk = ui.visuals().selection.bg_fill;
	let iz = zemin.lerp_to_gamma(renk, 0.30);
	// animation_time == 0 (azaltılmış hareket): dalga kaymaz, parça kaymaz.
	let hareket = ui.style().animation_time > 0.0;
	let zaman = if hareket { ui.input(|input| input.time) } else { 0.0 };
	let yaricap = KALINLIK / 2.0;
	let sol = rect.left() + yaricap;
	let sag = rect.right() - yaricap;
	let orta = rect.center().y;
	let x_of = |oran: f32| egui::lerp(sol..=sag, oran);
	// Yuvarlak uçlar dahil, parçalar arasında görünen boşluk BOSLUK kadar.
	let ara = KALINLIK + BOSLUK;

	let cizgi = |x0: f32, x1: f32, genlik: f32, dalga_boyu: f32, boya: egui::Color32| {
		if x1 - x0 < 0.5 {
			painter.circle_filled(egui::pos2(x0, orta), yaricap, boya);
			return;
		}
		// Saniyede bir dalga boyu; uzun süre açık kalsa da faz hassasiyeti düşmez.
		let kayma = zaman.fract() as f32;
		let adim = 1.0;
		let sayi = if genlik > 0.0 { ((x1 - x0) / adim).ceil().max(1.0) as usize } else { 1 };
		let noktalar = (0..=sayi).map(|i| {
			let x = if i == sayi { x1 } else { x0 + i as f32 * adim };
			let faz = ((x - sol) / dalga_boyu - kayma) * std::f32::consts::TAU;
			egui::pos2(x, orta + faz.sin() * genlik)
		}).collect::<Vec<_>>();
		let (ilk, son) = (noktalar[0], noktalar[sayi]);
		painter.add(egui::Shape::line(noktalar, egui::Stroke::new(KALINLIK, boya)));
		painter.circle_filled(ilk, yaricap, boya);
		painter.circle_filled(son, yaricap, boya);
	};
	let duz_iz = |x0: f32, x1: f32| {
		if x1 >= x0 {
			cizgi(x0, x1, 0.0, 40.0, iz);
		}
	};

	match ilerleme {
		Some(hedef) => {
			// Değer 500 ms'de yumuşakça yetişir.
			let oran = ui.ctx().animate_value_with_time(
				yanit.id.with("deger"), hedef.clamp(0.0, 1.0), if hareket { 0.5 } else { 0.0 });
			let var = m3_dalga_var(oran);
			// Genlik açılırken "standard", sönerken "emphasized accelerate".
			let egri: fn(f32) -> f32 = if var { m3_standart } else { |t| 1.0 - m3_hizlanan(1.0 - t) };
			let genlik = GENLIK * ui.ctx().animate_bool_with_time_and_easing(
				yanit.id.with("genlik"), var, if hareket { 0.5 } else { 0.0 }, egri);
			if oran > 0.0 {
				cizgi(x_of(0.0), x_of(oran), genlik, 40.0, renk);
				duz_iz(x_of(oran) + ara, sag);
			} else {
				duz_iz(sol, sag);
			}
			// Durdurma noktası: ilerleme üstüne gelince küçülerek kaybolur.
			let nokta = (sag - x_of(oran)).clamp(0.0, yaricap);
			if nokta > 0.0 {
				painter.circle_filled(egui::pos2(sag, orta), nokta, renk);
			}
		}
		None => {
			let mut iz_sagi = sag;
			// İlk parça sağda, ikincisi onun solundan gelir.
			for (kuyruk, bas) in m3_belirsiz_parcalar(zaman as f32) {
				if bas - kuyruk <= 0.0 {
					continue;
				}
				duz_iz(x_of(bas) + ara, iz_sagi);
				cizgi(x_of(kuyruk), x_of(bas), GENLIK, 20.0, renk);
				iz_sagi = x_of(kuyruk) - ara;
			}
			duz_iz(sol, iz_sagi);
		}
	}
}

fn video_loading_dialog(ctx: &egui::Context, title: &str, cancellable: bool) -> bool {
	video_loading_dialog_progress(ctx, title, None, None, cancellable)
}

/// Material 3 yükleme iletişim kutusu: başlık, destek metni, dalgalı ilerleme
/// ve sağda hizalı metin düğmesi. `ilerleme` verilirse gösterge kesindir.
/// İptal istenirse (düğme ya da Escape) `true` döner.
fn video_loading_dialog_progress(
	ctx: &egui::Context, title: &str, destek: Option<&str>, ilerleme: Option<f32>, cancellable: bool,
) -> bool {
	let stil = ctx.global_style();
	let metin = stil.visuals.text_color();
	let birincil = stil.visuals.selection.bg_fill;
	// M3 "surface container high": yüzey, metin rengine doğru %8 karışır.
	let kap = stil.visuals.window_fill.lerp_to_gamma(metin, 0.08);
	let cerceve = egui::Frame::new()
		.fill(kap)
		.corner_radius(28)
		.inner_margin(egui::Margin::same(24))
		.shadow(stil.visuals.popup_shadow);
	let response = egui::Modal::new(egui::Id::unique("video-loading")).frame(cerceve).show(ctx, |ui| {
		let width = (ctx.content_rect().width() - 96.0).clamp(130.0, 312.0);
		ui.set_width(width);
		ui.label(RichText::new(title).size(22.0).color(metin));
		if let Some(destek) = destek {
			ui.add_space(8.0);
			ui.label(RichText::new(destek).size(14.0).color(stil.visuals.weak_text_color()));
		}
		ui.add_space(20.0);
		m3_dalgali_ilerleme(ui, width, ilerleme, kap);
		ui.add_space(24.0);
		ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
			cancellable && ui.add(
				egui::Button::new(RichText::new("İptal").size(14.0).strong().color(birincil))
					.frame(false)
					.min_size(egui::vec2(64.0, 40.0)),
			).clicked()
		}).inner
	});
	ctx.request_repaint_after(std::time::Duration::from_millis(16));
	// Clicking outside the window must not accidentally cancel an open.
	response.inner || (cancellable && response.is_top_modal
		&& ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
}

impl Drop for PendingVideo {
	fn drop(&mut self) {
		self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
	}
}

struct OpenedVideo(Option<c_int>);

impl Drop for OpenedVideo {
	fn drop(&mut self) {
		if let Some(h) = self.0 {
			unsafe { velnosub_abi_video_close(h) };
		}
	}
}

struct PendingAudio {
	cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
	result: std::sync::mpsc::Receiver<Result<(OpenedAudio, String), String>>,
}

struct OpenedAudio(Option<c_int>);

impl Drop for OpenedAudio {
	fn drop(&mut self) {
		if let Some(h) = self.0 {
			unsafe { velnosub_abi_audio_close(h) };
		}
	}
}

impl Drop for PendingAudio {
	fn drop(&mut self) {
		self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
	}
}

extern "C" fn audio_cancelled(state: *const std::ffi::c_void) -> c_int {
	let state = unsafe { &*state.cast::<std::sync::atomic::AtomicBool>() };
	state.load(std::sync::atomic::Ordering::Relaxed).into()
}

struct LuaScript {
	source: CString,
	names: Vec<String>,
	#[cfg(target_os = "android")]
	filters: Vec<String>,
}

struct HistoryEntry {
	handle: c_int,
	revision: u64,
}

struct Misspelling {
	row: usize,
	span: std::ops::Range<usize>,
	revision: u64,
	word: String,
	replacement: String,
	suggestions: Vec<String>,
}

struct Translation {
	revision: u64,
	row: usize,
	block: usize,
	drafts: std::collections::BTreeMap<(usize, usize), String>,
}

struct TimingProcessor {
	revision: u64,
	styles: std::collections::BTreeMap<String, bool>,
	selected_only: bool,
	options: crate::timing_processor::Options,
}

struct ResampleDialog {
	revision: u64,
	source: (i32, i32),
	width: i32,
	height: i32,
	aspect_mode: i32,
}

struct Syllable {
	start: i32,
	end: i32,
	text: String,
}

struct KaraokeDialog {
	row: usize,
	revision: u64,
	syllables: Vec<Syllable>,
	selected: usize,
	boundary: i32,
	split_at: usize,
	drag_boundary: bool,
	peaks: Option<(Vec<i16>, Vec<i16>)>,
}

struct KanjiDialog {
	revision: u64,
	source_row: usize,
	target_row: usize,
	source: Vec<Syllable>,
	target: Vec<String>,
	matches: Vec<(usize, usize)>,
	source_count: usize,
	target_count: usize,
}

pub struct GridApp {
	subtitle_encoding: &'static str,
	preferred_theme: Option<Tema>,
	system_colors: bool,
	high_contrast: bool,
	/// Discord Rich Presence: açık mı, dosya adı paylaşılsın mı.
	discord: bool,
	discord_dosya: bool,
	presence: Option<Presence>,
	/// Kimlik yokken her karede yeniden denememek için.
	presence_denendi: bool,
	/// Menü/kısayoldan istenen oynatma komutu (bir sonraki karede işlenir).
	oynat_komutu: Option<OynatKomutu>,
	appearance_key: Option<(Tema, u32, u32, bool)>,
	hotkeys: crate::hotkeys::Hotkeys,
	hotkeys_window: bool,
	hotkey_capture: Option<crate::hotkeys::Action>,
	multi_select: bool,
	marked_rows: std::collections::BTreeSet<usize>,
	translation: Option<Translation>,
	spelling_open: bool,
	dictionary_rules: Option<String>,
	dictionary_words: Option<String>,
	dictionary: Option<spellbook::Dictionary>,
	misspelling: Option<Misspelling>,
	lua_scripts: std::collections::BTreeMap<String, LuaScript>,
	macro_form: Option<MacroForm>,
	#[cfg(target_os = "android")]
	macro_export: Option<MacroExport>,
	lua_window: bool,
	#[cfg(any(windows, target_os = "android"))]
	module_name: String,
	font_collector: Option<(u64, Vec<FontUsage>)>,
	command_query: Option<String>,
	handle: Option<c_int>,
	rows: Vec<Row>,
	source_rows: std::collections::HashMap<c_int, String>,
	/// Çekirdek her belge kopyasında satırlara yeni kimlik verir; kopya
	/// kimliğini satırın ilk kimliğine bağlar.
	ilk_kimlik: std::collections::HashMap<c_int, c_int>,
	#[cfg(windows)]
	windows_close: bool,
	path: Option<String>,
	save_path: Option<String>,
	current_revision: u64,
	saved_revision: u64,
	next_revision: u64,
	bekleyen_belge: Option<PendingDocumentAction>,
	kayit_hedefi: Option<String>,
	#[cfg(target_os = "android")]
	android_belge: Option<AndroidBelge>,
	#[cfg(target_os = "android")]
	android_saved_snapshot: Option<std::path::PathBuf>,
	#[cfg(target_os = "android")]
	android_ready: bool,
	note: String,
	video: Option<VideoSection>,
	pending_video: Option<PendingVideo>,
	audio: Option<AudioSection>,
	pending_audio: Option<PendingAudio>,
	// P5.5: kendi dosyalarını açma — uygulamaiçi tarayıcı
	tarayici: Tarayici,
	stiller: Vec<StyleRow>,
	dialog: Option<DialogSection>,
	// P4.6 dilim 2: ASS önizleme (video üstünde saydam dokuya binen kare)
	oniz: Oniz,
	// P8: seçili satır üzerinde görsel typesetting (taşı/ölçek/Z döndür)
	typeset: Option<Typeset>,
	// P4.6 dilim 2: arayüz düzeni — varsayılan Otomatik (yatayda Aegisub,
	// dikeyde mobil); Mobil/Masaüstü ayarlardan/seçimden sabitlenir
	// (`velnosub-ui.json`; VELNOSUB_UI_JSON ortam değişkeniyle yol geçilir)
	duzen: Duzen,
	// P4.8.1: masaüstü yüzeyi ölçeği — ppp = ppp_base × zoom; Mobil'e
	// dönüşte tabana döner
	zoom: f32,
	ppp_base: Option<f32>,
	aktif: Sekme,
	// Task 6: kompakt ses şeridinden açılan tam zamanlama penceresi
	ses_win: bool,
	// P4.8.2: seçili satır (aegisub edit kutusu bu satıra bağlanır)
	secili: Option<usize>,
	// P5.4 gece: geri/ileri anlık görüntüleri + koalema zamanı
	undo_s: Vec<HistoryEntry>,
	redo_s: Vec<HistoryEntry>,
	son_an: Option<(usize, std::time::Instant)>,
	// P5.4 gece: Ara-Bul + zaman kaydırıcı pencere durumları
	ara_win: bool,
	ara_metin: String,
	ara_yeni: String,
	shift_win: bool,
	shift_ms: i32,
	shift_tum: bool,
	timing_processor: Option<TimingProcessor>,
	resample_dialog: Option<ResampleDialog>,
	karaoke_dialog: Option<KaraokeDialog>,
	kanji_dialog: Option<KanjiDialog>,
	// P8.1: tam stil yöneticisi penceresi + seçili stil
	stil_win: bool,
	stil_sec: usize,
	catalog_name: String,
	/// Aegisub paritesi için eklenen pencerelerin ve kiplerin durumu.
	ek: EkDurum,
}

/// Arayüz düzeni. `Otomatik` ekran yönüne göre seçer (yatay + geniş →
/// Aegisub, aksi mobil); `Secim` yalnızca elle açılan ilk seçim ekranıdır.
#[derive(PartialEq, Clone, Copy)]
enum Duzen {
	Fluent,
	Otomatik,
	Secim,
	Mobil,
	Masaustu,
}

/// Video bölmesi ile sağ yan arasındaki boşluk.
const BOLME_ARASI: f32 = 4.0;

/// Menüden ya da kısayoldan gelen oynatma komutu; `video_denetimleri` işler.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OynatKomutu {
	/// Geçerli kareden videonun sonuna kadar.
	Tam,
	/// Seçili satırın penceresi.
	Satir,
	Duraklat,
}

/// Kullanıcının seçebileceği düzenler; Görünüm menüsü ve Ayarlar penceresi
/// aynı listeyi kullanır, böylece ikisi birbirinden ayrışamaz.
/// (`Secim` yalnızca elle açılan ilk seçim ekranıdır, listede yoktur.)
const DUZENLER: [(Duzen, &str); 4] = [
	(Duzen::Otomatik, "Otomatik (ekrana göre)"),
	(Duzen::Mobil, "Mobil UI"),
	(Duzen::Masaustu, "Masaüstü UI (Aegisub)"),
	(Duzen::Fluent, "Fluent çalışma alanı"),
];

/// Mobil çalışma alanının dört kalıcı sekmesi.
#[derive(PartialEq, Clone, Copy)]
enum Sekme {
	Altyazi,
	Zamanlama,
	Dizgi,
	Ayarlar,
}

/// Arayüz ayar dosyası yolu: `VELNOSUB_UI_JSON` varsa o, yoksa çalışma
/// dizinindeki `velnosub-ui.json` (ABI config yolu konvensiyonuyla aynı).
fn ayar_yolu() -> String {
	std::env::var("VELNOSUB_UI_JSON").unwrap_or_else(|_| "velnosub-ui.json".into())
}

fn hotkeys_path() -> std::path::PathBuf {
	std::path::PathBuf::from(ayar_yolu()).with_extension("keys")
}

/// Arayüz teması: koyu varsayılan; açık tema Ayarlar'dan seçilir
/// (denetim bulgu 7).
#[derive(PartialEq, Clone, Copy)]
pub enum Tema {
	Koyu,
	Acik,
}

/// Ayar dosyasında okunan değerler; eksik alan None kalır (o alan için
/// varsayılan kullanılır: düzen Otomatik, tema koyu).
pub struct Ayar {
	pub duzen: Option<String>,
	pub tema: Option<String>,
	system_colors: bool,
	high_contrast: bool,
	/// Discord durumu: eksikse açık sayılır (varsayılan açık, Ayarlar'dan kapatılır).
	discord: bool,
	discord_dosya: bool,
}

/// `{ "anahtar": "deger" }` biçimi için sade tarayıcı: anahtarı bulup
/// ondan sonraki ilk tırnaklı parçayı döner. Yalnız bizim yazdığımız
/// `velnosub-ui.json` beklenir; dosya yoksa/okunamazsa varsayılan Otomatik
/// kullanılır (None döner).
fn deger_bul(icerik: &str, anahtar: &str) -> Option<String> {
	let cap = format!("\"{anahtar}\"");
	let bas = icerik.find(&cap)? + cap.len();
	let kalan = &icerik[bas..];
	let i = kalan.find('"')? + 1;
	let kalan2 = &kalan[i..];
	let j = kalan2.find('"')?;
	Some(kalan2[..j].to_string())
}

/// Ayar dosyasını okur; dosya yoksa boş Ayar döner — bu durumda uygulama
/// varsayılan Otomatik/koyu ile açılır (düzen seçimi sorulmaz).
pub fn ayar_yukle() -> Ayar {
	let bos = Ayar {
		duzen: None,
		tema: None,
		system_colors: false,
		high_contrast: false,
		discord: true,
		discord_dosya: true,
	};
	let icerik = match std::fs::read_to_string(ayar_yolu()) {
		Ok(k) => k,
		Err(_) => return bos,
	};
	Ayar {
		duzen: deger_bul(&icerik, "ui"),
		tema: deger_bul(&icerik, "tema"),
		system_colors: deger_bul(&icerik, "sistem_renkleri").as_deref() == Some("açık"),
		high_contrast: deger_bul(&icerik, "yüksek_kontrast").as_deref() == Some("açık"),
		discord: deger_bul(&icerik, "discord").as_deref() != Some("kapalı"),
		discord_dosya: deger_bul(&icerik, "discord_dosya").as_deref() != Some("kapalı"),
	}
}

#[cfg(test)]
fn ayar_yaz(duzen: &str, tema: &str) -> std::io::Result<()> {
	let settings = ayar_yukle();
	write_appearance(
		duzen, tema, settings.system_colors, settings.high_contrast,
		settings.discord, settings.discord_dosya,
	)
}

fn write_appearance(
	duzen: &str, tema: &str, system_colors: bool, high_contrast: bool,
	discord: bool, discord_dosya: bool,
) -> std::io::Result<()> {
	let enabled = |value| if value { "açık" } else { "kapalı" };
	std::fs::write(
		ayar_yolu(),
		format!(
			"{{ \"ui\": \"{duzen}\", \"tema\": \"{tema}\", \"sistem_renkleri\": \"{}\", \"yüksek_kontrast\": \"{}\", \"discord\": \"{}\", \"discord_dosya\": \"{}\" }}\n",
			enabled(system_colors), enabled(high_contrast), enabled(discord), enabled(discord_dosya),
		),
	)
}

/// WCAG 2.1 göreli parlaklığı (sRGB doğrusallaştırma) — ölçüm ve tamir
/// aynı formülü paylaşır.
fn parlaklik(c: egui::Color32) -> f64 {
	fn lin(v: f64) -> f64 {
		if v <= 0.04045 {
			v / 12.92
		} else {
			((v + 0.055) / 1.055).powf(2.4)
		}
	}
	0.2126 * lin(c.r() as f64 / 255.0)
		+ 0.7152 * lin(c.g() as f64 / 255.0)
		+ 0.0722 * lin(c.b() as f64 / 255.0)
}

/// WCAG kontrast oranı (1:1 .. 21:1) — denetim 2'nin ölçüm kolu.
pub fn kontrast(ust: egui::Color32, alt: egui::Color32) -> f64 {
	let a = parlaklik(ust);
	let b = parlaklik(alt);
	let (acik, koyu) = if a > b { (a, b) } else { (b, a) };
	(acik + 0.05) / (koyu + 0.05)
}

/// Kontrast tamiri (denetim 2): egui'nin varsayılan soluk metni koyu
/// zeminde 4.5:1'ın altında kalıyor; tamir temasına uygun kaynak-griye
/// sabitler (koyuda 170, aç beyazda 90). Ölçüyü tests::mod doğrular.
pub fn stil_tamir(style: &mut egui::Style, tema: Tema) {
	let zayif = match tema {
		Tema::Koyu => egui::Color32::from_gray(170),
		Tema::Acik => egui::Color32::from_gray(90),
	};
	style.visuals.weak_text_color = Some(zayif);
}

fn apply_material_colors(style: &mut egui::Style, (theme, accent, surface, high_contrast): (Tema, u32, u32, bool)) {
	use egui::Color32;
	let rgb = |color: u32| Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
	let accent = rgb(accent);
	let surface = rgb(surface);
	let dark = theme == Tema::Koyu;
	style.visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
	stil_tamir(style, theme);
	let visuals = &mut style.visuals;
	let foreground = if kontrast(Color32::BLACK, accent) >= kontrast(Color32::WHITE, accent) {
		Color32::BLACK
	} else {
		Color32::WHITE
	};
	visuals.panel_fill = surface;
	visuals.window_fill = surface;
	visuals.selection.bg_fill = accent;
	visuals.selection.stroke.color = foreground;
	// egui `strong()` metnini `active` renginden alır; vurgu üstü renk verilirse
	// başlıklar koyu zeminde siyah kalırdı.
	visuals.widgets.active.bg_fill = surface.lerp_to_gamma(accent, 0.35);
	visuals.widgets.active.weak_bg_fill = visuals.widgets.active.bg_fill;
	visuals.widgets.active.fg_stroke.color = if dark { Color32::WHITE } else { Color32::BLACK };
	if dark { visuals.error_fg_color = Color32::from_rgb(255, 120, 120); }
	if high_contrast {
		let contrast = if dark { Color32::WHITE } else { Color32::BLACK };
		visuals.weak_text_color = Some(contrast);
		visuals.widgets.noninteractive.fg_stroke.color = contrast;
		visuals.widgets.inactive.fg_stroke.color = contrast;
	}
}

fn system_appearance() -> [u32; 5] {
	#[cfg(target_os = "android")]
	{
		let mut colors = [0; 5];
		unsafe { velnosub_abi_appearance(colors.as_mut_ptr()) };
		colors
	}
	#[cfg(not(target_os = "android"))]
	{ [0; 5] }
}

/// Tek satırlık metin alanını görünür kenarlıkla çizer (Aegisub'daki gibi).
/// Varsayılan egui alanı koyu temada zeminle aynı renkte olduğundan
/// kenarlıksız hâli neredeyse görünmezdi.
/// "0:00:00.00" için tek aralıklı saat alanı genişliği (iç boşluk hariç).
const SAAT_GEN: f32 = 104.0;

/// Sarılan satırda birlikte kalması gereken grubun önünde çağrılır: grup
/// kalan yere sığmıyorsa yeni satır, grubun ortasında değil başında açılır.
fn grup_sigdir(ui: &mut egui::Ui, genislik: f32) {
	if ui.available_size_before_wrap().x < genislik {
		ui.end_row();
		// Yoksa ilk öğe, ardından gelen yüksek kutulara göre ortalanmaz.
		ui.set_row_height(ui.spacing().interact_size.y);
	}
}

fn cerceveli_alan(ui: &mut egui::Ui, alan: TextEdit<'_>) -> egui::Response {
	let kenar = ui.visuals().widgets.noninteractive.bg_stroke;
	egui::Frame::new()
		.stroke(kenar)
		.corner_radius(3)
		.inner_margin(egui::Margin::symmetric(3, 1))
		.show(ui, |ui| ui.add(alan.frame(egui::Frame::NONE)))
		.inner
}

/// Durum mesajı değişince metin kısa bir an vurgulu renkten normale döner:
/// "bir şey oldu" geri bildirimi, süs değil (ilke: geri bildirim 100–400 ms).
/// Durum `GridApp`'te değil egui belleğinde (`salt` başına) tutulur; mesaj
/// aynı kaldıkça çizim istemez. `animation_time == 0` ise (azaltılmış hareket)
/// hiç animasyon yapılmaz.
fn durum_notu(ui: &egui::Ui, salt: &str, note: &str, zayif: bool) -> RichText {
	const SURE: f64 = 0.4;
	let visuals = ui.visuals();
	let son = if zayif { visuals.weak_text_color() } else { visuals.text_color() };
	let metin = RichText::new(note);
	if ui.style().animation_time <= 0.0 {
		return metin.color(son);
	}
	let mut h = std::collections::hash_map::DefaultHasher::new();
	std::hash::Hash::hash(note, &mut h);
	let imza = std::hash::Hasher::finish(&h);
	let simdi = ui.input(|i| i.time);
	let id = egui::Id::unique(("durum_notu", salt));
	let basla = ui.data_mut(|d| {
		let kayit = d.get_temp::<(u64, f64)>(id).filter(|k| k.0 == imza).unwrap_or((imza, simdi));
		d.insert_temp(id, kayit);
		kayit.1
	});
	let t = ((simdi - basla) / SURE).clamp(0.0, 1.0) as f32;
	if t >= 1.0 {
		return metin.color(son);
	}
	ui.ctx().request_repaint();
	let ease_out = 1.0 - (1.0 - t).powi(3);
	metin.color(visuals.strong_text_color().lerp_to_gamma(son, ease_out))
}

/// Video denetimlerinin bu karede ürettiği istekler (self ödünç çakışmasını
/// önlemek için `self.video` bloğunun dışında işlenir).
#[derive(Default)]
struct VideoIstek {
	v_hata: Option<String>,
	oynat_istek: bool,
	oynat_d0ornek: i64,
	oynat_adet: i64,
	dur_istek: bool,
	oyn_bas: i64,
	oyn_son: i64,
	oyn_rate: i64,
	oyn_toplam: i64,
	/// Etkin satırın başı ve sonu (ms).
	satir_araligi: Option<(i64, i64)>,
}


impl GridApp {
	/// config'i bir kez hazırla; `open` verilmişse dosyayı aç.
	pub fn new(open: Option<String>, save: Option<String>) -> Self {
		if INIT_OK.get().is_none() {
			let cfg = std::env::var("VELNOSUB_CONFIG_JSON")
				.unwrap_or_else(|_| "default_config.json".into());
			let ok_rc = CString::new(cfg)
				.map(|ok| unsafe { velnosub_abi_init(ok.as_ptr()) })
				.unwrap_or(-1);
			let _ = INIT_OK.set(ok_rc == 0);
			if ok_rc == 0 {
				// 1500+ yazı tipi olabilir: taramayı arayüzü bekletmeden arka planda yap.
				let _ = std::thread::Builder::new().name("velnosub-fontlar".into())
					.spawn(|| unsafe { velnosub_abi_fonts_prewarm() });
			}
		}
		let settings = ayar_yukle();
		let mut app = Self {
			multi_select: false,
			subtitle_encoding: "UTF-8",
			preferred_theme: match settings.tema.as_deref() {
				Some("sistem") => None,
				Some("acik") => Some(Tema::Acik),
				_ => Some(Tema::Koyu),
			},
			system_colors: settings.system_colors,
			high_contrast: settings.high_contrast,
			discord: settings.discord,
			discord_dosya: settings.discord_dosya,
			presence: None,
			presence_denendi: false,
			oynat_komutu: None,
			appearance_key: None,
			hotkeys: crate::hotkeys::Hotkeys::load(&hotkeys_path()),
			hotkeys_window: false,
			hotkey_capture: None,
			marked_rows: Default::default(),
			translation: None,
			spelling_open: false,
			dictionary_rules: None,
			dictionary_words: None,
			dictionary: None,
			misspelling: None,
			lua_scripts: Default::default(),
			macro_form: None,
			#[cfg(target_os = "android")]
			macro_export: None,
			lua_window: false,
			#[cfg(any(windows, target_os = "android"))]
			module_name: String::new(),
			font_collector: None,
			command_query: None,
			handle: None,
			rows: Vec::new(),
			source_rows: Default::default(),
			ilk_kimlik: Default::default(),
			#[cfg(windows)]
			windows_close: false,
			path: None,
			save_path: None,
			current_revision: 0,
			saved_revision: 0,
			next_revision: 1,
			bekleyen_belge: None,
			kayit_hedefi: None,
			#[cfg(target_os = "android")]
			android_belge: None,
			#[cfg(target_os = "android")]
			android_saved_snapshot: None,
			#[cfg(target_os = "android")]
			android_ready: false,
			note: "açık dosya yok".into(),
			video: None,
			pending_video: None,
			audio: None,
			pending_audio: None,
			tarayici: Tarayici::yeni(),
			stiller: Vec::new(),
			dialog: None,
			duzen: if cfg!(windows) { Duzen::Fluent } else { Duzen::Otomatik },
			zoom: if cfg!(windows) { 1.0 } else { 0.8 },
			ppp_base: None,
			secili: None,
			undo_s: Vec::new(),
			redo_s: Vec::new(),
			son_an: None,
			ara_win: false,
			ara_metin: String::new(),
			ara_yeni: String::new(),
			shift_win: false,
			shift_ms: 1000,
			shift_tum: true,
			timing_processor: None,
			resample_dialog: None,
			karaoke_dialog: None,
			kanji_dialog: None,
			stil_win: false,
			stil_sec: 0,
			catalog_name: "Varsayılan".into(),
			ek: EkDurum::default(),
			aktif: Sekme::Altyazi,
			ses_win: false,
			oniz: Oniz::default(),
			typeset: None,
		};
		match ayar_yukle().duzen.as_deref() {
			Some("otomatik") => app.duzen = Duzen::Otomatik,
			Some("mobil") => app.duzen = Duzen::Mobil,
			Some("masaustu") => app.duzen = Duzen::Masaustu,
			Some("fluent") => app.duzen = Duzen::Fluent,
			_ => {}
		}
		if let Some(p) = open {
			if let Err(e) = app.load(&p) {
				app.note = format!("açılamadı: {e}");
			} else if let Some(save) = save {
				app.save_path = Some(save);
			}
		} else {
			app.new_document();
		}
		if let Ok(v) = std::env::var("VELNOSUB_VIDEO") {
			app.video_ac(&v);
		}
		if let Ok(s) = std::env::var("VELNOSUB_AUDIO") {
			app.ses_ac(&s);
		}
		if let Ok(s) = std::env::var("VELNOSUB_DIALOG") {
			match load_dialog(&s) {
				Ok(d) => {
					app.note = format!("form: {} alan", d.alanlar.len());
					app.dialog = Some(d);
				}
				Err(e) => app.note = format!("form açılamadı: {e}"),
			}
		}
		app
	}

	/// P5.4 gece: satır kümesini ABI'den yeniden çeker (load/ekle/sil/undo
	/// sonrası indeks kaçmasını tek noktadan çözer)
	fn yerles(&mut self) {
		let Some(h) = self.handle else { return; };
		let mut rows = Vec::<Row>::new();
		let result = unsafe {
			velnosub_abi_read_rows(h, (&mut rows as *mut Vec<Row>).cast(), read_row)
		};
		if result != 0 {
			self.note = last_error();
			return;
		}
		for row in &mut rows {
			if let Some(&ilk) = self.ilk_kimlik.get(&row.id) { row.id = ilk; }
		}
		self.rows = rows;
		self.secili = self.secili.filter(|&i| i < self.rows.len());
		self.katlari_oku();
	}

	/// Belgenin kopyasını alır (hata: negatif) ve satır kimliklerini eşler.
	fn anlik_al(&mut self, h: c_int) -> c_int {
		let kopya = unsafe { velnosub_abi_snapshot(h) };
		if kopya < 0 { return kopya; }
		let kimlikler = |h: c_int| {
			let mut liste = Vec::<c_int>::new();
			let sonuc = unsafe { velnosub_abi_read_rows(h, (&mut liste as *mut Vec<c_int>).cast(), read_row_id) };
			(sonuc == 0).then_some(liste).unwrap_or_default()
		};
		for (eski, yeni) in kimlikler(h).into_iter().zip(kimlikler(kopya)) {
			let ilk = self.ilk_kimlik.get(&eski).copied().unwrap_or(eski);
			self.ilk_kimlik.insert(yeni, ilk);
		}
		kopya
	}

	fn belge_degisti(&self) -> bool {
		self.current_revision != self.saved_revision
	}

	fn gecmisi_temizle(gecmis: &mut Vec<HistoryEntry>) {
		for entry in gecmis.drain(..) {
			unsafe { velnosub_abi_close(entry.handle) };
		}
	}

	fn an_tut(&mut self, metin_satiri: Option<usize>) -> bool {
		let Some(h) = self.handle else { return false };
		let simdi = std::time::Instant::now();
		if let (Some(i), Some((onceki, zaman))) = (metin_satiri, self.son_an) {
			if i == onceki && simdi.duration_since(zaman) < std::time::Duration::from_secs(2) {
				self.son_an = Some((i, simdi));
				return true;
			}
		}
		let an = self.anlik_al(h);
		if an < 0 {
			self.note = format!("geçmiş kaydedilemedi: {}", last_error());
			return false;
		}
		self.gecmise_ekle(an);
		self.son_an = metin_satiri.map(|i| (i, simdi));
		true
	}

	fn gecmise_ekle(&mut self, h: c_int) {
		self.undo_s.push(HistoryEntry { handle: h, revision: self.current_revision });
		self.current_revision = self.next_revision;
		self.next_revision += 1;
		while self.undo_s.len() > ayarlar::sayi("Limits/Undo Levels").max(2) as usize {
			unsafe { velnosub_abi_close(self.undo_s.remove(0).handle) };
		}
		Self::gecmisi_temizle(&mut self.redo_s);
	}

	fn open_font_collector(&mut self) {
		let Some(handle) = self.handle else { return };
		let mut entries = Vec::<FontUsage>::new();
		let code = unsafe { velnosub_abi_collect_fonts(
			handle, (&mut entries as *mut Vec<FontUsage>).cast(), report_font,
		) };
		if code == 0 {
			self.font_collector = Some((self.current_revision, entries));
		} else {
			self.note = format!("Yazı tipleri taranamadı: {}", last_error());
		}
	}

	fn font_ekle(&mut self, filename: &str) {
		let Some(h) = self.handle else {
			self.note = "font eklemek için bir altyazı aç".into();
			return;
		};
		let Ok(name) = CString::new(filename) else {
			self.note = "geçersiz font yolu".into();
			return;
		};
		let snapshot = self.anlik_al(h);
		if snapshot < 0 {
			self.note = last_error();
			return;
		}
		if unsafe { velnosub_abi_attach_font(h, name.as_ptr()) } < 0 {
			self.note = last_error();
			unsafe { velnosub_abi_close(snapshot) };
			return;
		}
		self.gecmise_ekle(snapshot);
		self.son_an = None;
		self.oniz = Oniz::default();
		unsafe { velnosub_abi_render_close(h) };
		self.note = "Yazı tipi ASS belgesine eklendi".into();
	}

	fn load_spelling_file(&mut self, path: &str, rules: bool) {
		let content = match std::fs::read_to_string(path) {
			Ok(content) => content,
			Err(e) => {
				self.note = format!("UTF-8 sözlük dosyası okunamadı: {e}");
				return;
			}
		};
		if rules { self.dictionary_rules = Some(content); }
		else { self.dictionary_words = Some(content); }
		self.misspelling = None;
		self.spelling_open = true;
		let Some((aff, dic)) = self.dictionary_rules.as_ref().zip(self.dictionary_words.as_ref()) else {
			return;
		};
		match spellbook::Dictionary::new(aff, dic) {
			Ok(mut dictionary) => {
				Self::sozluk_ekini_kat(&mut dictionary);
				self.dictionary = Some(dictionary);
				self.note = "Sözlük yüklendi".into();
			}
			Err(e) => self.note = format!("Sözlük yüklenemedi: {e}"),
		}
	}

	fn find_misspelling(&mut self, start_row: usize, start_byte: usize) {
		let Some(dictionary) = self.dictionary.as_ref() else { return };
		self.misspelling = self.rows.iter().enumerate().skip(start_row).find_map(|(row, line)| {
			if line.yorum { return None; }
			let span = crate::spelling::words(&line.text).find(|span| {
				(row != start_row || span.start >= start_byte) && !dictionary.check(&line.text[span.clone()])
			})?;
			let word = line.text[span.clone()].to_owned();
			let mut suggestions = Vec::new();
			dictionary.suggest(&word, &mut suggestions);
			Some(Misspelling {
				row, span, revision: self.current_revision, replacement: word.clone(), word, suggestions,
			})
		});
		self.note = if self.misspelling.is_some() { String::new() } else { "Başka sözcük bulunamadı".into() };
	}

	fn spelling_window(&mut self, ctx: &egui::Context) {
		let mut open = self.spelling_open;
		if !open { return; }
		if self.misspelling.as_ref().is_some_and(|word| word.revision != self.current_revision) {
			self.misspelling = None;
		}
		pencereler::pencere(ctx, "Yazım denetimi", &mut open).show(ctx, |ui| {
			ui.horizontal_wrapped(|ui| {
				if ui.button(".aff aç…").clicked() { self.tarayici_ac(SecimTur::DictionaryRules); }
				if ui.button(".dic aç…").clicked() { self.tarayici_ac(SecimTur::DictionaryWords); }
				if ui.add_enabled(self.dictionary.is_some(), egui::Button::new("Baştan tara")).clicked() {
					self.find_misspelling(0, 0);
				}
			});
			if let Some(mut word) = self.misspelling.take() {
				ui.label(format!("Satır {} · {}", word.row + 1, word.word));
				ui.horizontal_wrapped(|ui| {
					for suggestion in word.suggestions.iter().take(6) {
						if ui.button(suggestion).clicked() { word.replacement.clone_from(suggestion); }
					}
				});
				ui.text_edit_singleline(&mut word.replacement);
				if ui.button("Değiştir").clicked() {
					let mut text = self.rows[word.row].text.clone();
					text.replace_range(word.span.clone(), &word.replacement);
					let next = word.span.start + word.replacement.len();
					if self.apply_row_batch(vec![word.row], "Yazım düzeltildi", |handle, row| edit_line(handle, row, &text)) {
						self.find_misspelling(word.row, next);
					} else {
						self.misspelling = Some(word);
					}
				} else if ui.button("Atla").clicked() {
					self.find_misspelling(word.row, word.span.end);
				} else {
					self.misspelling = Some(word);
				}
			}
			ui.label(&self.note);
		});
		self.spelling_open = open;
	}

	fn open_translation(&mut self) {
		let row = self.secili.unwrap_or(0);
		let start = (row..self.rows.len()).chain(0..row).find(|&index| {
			!self.translation_blocks(index).is_empty()
		});
		if let Some(row) = start {
			self.translation = Some(Translation {
				revision: self.current_revision,
				row,
				block: 0,
				drafts: Default::default(),
			});
		}
	}

	fn translation_blocks(&self, row: usize) -> Vec<std::ops::Range<usize>> {
		let Some(row) = self.rows.get(row).filter(|row| !row.yorum) else { return Vec::new() };
		crate::ass_tags::translation_ranges(&row.text)
	}

	fn apply_translation(&mut self, state: &Translation) -> bool {
		if state.revision != self.current_revision { return false; }
		let mut translated = std::collections::BTreeMap::new();
		let mut block_ranges = Vec::new();
		let mut previous = None;
		for (&(row, block), value) in state.drafts.iter().rev() {
			if previous != Some(row) {
				block_ranges = self.translation_blocks(row);
				previous = Some(row);
			}
			let line = translated.entry(row).or_insert_with(|| self.rows[row].text.clone());
			let text = value.replace("\r\n", "\\N").replace(['\r', '\n'], "\\N");
			line.replace_range(block_ranges[block].clone(), &text);
		}
		let rows = translated.keys().copied().collect();
		self.apply_row_batch(rows, "Çeviri uygulandı", |handle, row| {
			edit_line(handle, row, &translated[&row])
		})
	}

	fn translation_window(&mut self, ctx: &egui::Context) {
		let Some(mut state) = self.translation.take() else { return };
		if state.revision != self.current_revision { return; }
		let blocks = self.translation_blocks(state.row);
		let Some(block) = blocks.get(state.block) else { return };
		let source = &self.rows[state.row].text[block.clone()];
		let key = (state.row, state.block);
		let mut draft = state.drafts.get(&key).cloned().unwrap_or_default();
		let mut cancel = false;
		let mut apply = false;
		let mut step = 0;
		let mut oynat = false;
		egui::Modal::new(egui::Id::unique("translation")).show(ctx, |ui| {
			let width = (ctx.content_rect().width() - 52.0).clamp(150.0, 460.0);
			ui.set_width(width);
			ui.heading("Çeviri asistanı");
			ui.label(format!("Satır {} / {} · Metin {} / {}", state.row + 1, self.rows.len(), state.block + 1, blocks.len()));
			ui.label(RichText::new("Kaynak").strong().color(ui.visuals().text_color()));
			ScrollArea::vertical().max_height(90.0).show(ui, |ui| { ui.label(source); });
			ui.label(RichText::new("Çeviri").strong().color(ui.visuals().text_color()));
			// Aegisub tuşları: Enter ve PageDown sonraki, PageUp önceki, Insert kaynağı yazar, F8 oynatır.
			let tus = |tus| ui.input_mut(|girdi| {
				let yalin = girdi.events.iter().any(|olay| matches!(olay,
					egui::Event::Key { key, pressed: true, modifiers, .. } if *key == tus && modifiers.is_none()));
				yalin && girdi.consume_key(egui::Modifiers::NONE, tus)
			});
			if tus(egui::Key::Enter) || tus(egui::Key::PageDown) { step = 1; }
			if tus(egui::Key::PageUp) { step = -1; }
			let kaynak_yaz = tus(egui::Key::Insert);
			oynat = tus(egui::Key::F8);
			if kaynak_yaz { draft.push_str(source); }
			let yanit = ui.add(TextEdit::multiline(&mut draft).desired_width(width).hint_text("Çeviriyi yaz")
				.return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter)));
			pencereler::ilk_odak(ui, &yanit);
			if step != 0 { yanit.request_focus(); }
			if yanit.changed() || kaynak_yaz {
				if draft == source {
					state.drafts.remove(&key);
				} else {
					state.drafts.insert(key, draft.clone());
				}
			}
			ui.horizontal_wrapped(|ui| {
				if ui.add_enabled(state.row > 0 || state.block > 0, egui::Button::new("Önceki")).clicked() { step = -1; }
				if ui.add_enabled(state.row + 1 < self.rows.len() || state.block + 1 < blocks.len(), egui::Button::new("Sonraki")).clicked() { step = 1; }
				if self.video.is_some() && ui.button("Oynat").on_hover_text("F8").clicked() { oynat = true; }
				if ui.button("Kaynağı kullan").clicked() {
					state.drafts.remove(&key);
				}
				apply = ui.add_enabled(!state.drafts.is_empty(), egui::Button::new("Uygula")).clicked();
				cancel = ui.button("Vazgeç").on_hover_text("Yazılan çevirileri atar").clicked();
			});
			// Aegisub'da Esc pencereyi kapatır, o ana kadarki çeviriler kalır.
			if ui.input_mut(|girdi| girdi.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
				apply = !state.drafts.is_empty();
				cancel = !apply;
			}
		});
		if oynat && self.video.is_some() {
			self.secili = Some(state.row);
			self.oynat_komutu = Some(OynatKomutu::Satir);
		}
		if apply {
			if !self.apply_translation(&state) {
				self.translation = Some(state);
			}
		} else if !cancel {
			if step > 0 {
				if state.block + 1 < blocks.len() {
					state.block += 1;
				} else if let Some(row) = (state.row + 1..self.rows.len()).find(|&row| !self.translation_blocks(row).is_empty()) {
					state.row = row;
					state.block = 0;
				}
			} else if step < 0 {
				if state.block > 0 {
					state.block -= 1;
				} else if let Some((row, count)) = (0..state.row).rev().find_map(|row| {
					let count = self.translation_blocks(row).len();
					(count > 0).then_some((row, count))
				}) {
					state.row = row;
					state.block = count - 1;
				}
			}
			self.translation = Some(state);
		}
	}

	fn komut_paleti(&mut self, ctx: &egui::Context) {
		let Some(mut query) = self.command_query.take() else { return };
		let mut open = true;
		let genislik = (ctx.content_rect().width() - 36.0).clamp(240.0, 520.0);
		let selected = pencereler::pencere(ctx, "Komut paleti", &mut open).default_width(genislik).show(ctx, |ui| {
			// Metin kutusundan önce alınır; yoksa Enter ve oklar kutuda kalırdı.
			let tuslar = ui.input_mut(|girdi| (
				girdi.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
				girdi.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
				girdi.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
			));
			ui.add(TextEdit::singleline(&mut query).hint_text("Komut ara").desired_width(f32::INFINITY)).request_focus();
			self.komut_listesi(ui, &query, tuslar)
		}).and_then(|window| window.inner).flatten();
		if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) { open = false; }
		if let Some(komut) = selected {
			self.komut_calistir(komut, ctx);
		} else if open {
			self.command_query = Some(query);
		}
	}

	fn lua_yukle(&mut self, path: &str) {
		let result = (|| {
			let extension = std::path::Path::new(path).extension()
				.and_then(|ext| ext.to_str()).unwrap_or_default().to_ascii_lowercase();
			if extension != "lua" && extension != "moon" {
				return Err("Lua veya MoonScript dosyası seç (.lua, .moon)".into());
			}
			let source = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
			let source = source.trim_start_matches('\u{feff}');
			let code = if extension == "moon" {
				use std::fmt::Write;
				let mut literal = String::with_capacity(source.len() * 4);
				for byte in source.bytes() {
					write!(literal, "\\{byte:03}").unwrap();
				}
				let compiler = include_str!("../../automation/include/moonscript.lua");
				format!("local moon = (function()\n{compiler}\nend)()\nassert(moon.loadstring(\"{literal}\"))()")
			} else {
				source.to_owned()
			};
			let source = CString::new(code).map_err(|err| err.to_string())?;
			let mut shim = String::from("aegisub.__mobile_context = {script = \"");
			use std::fmt::Write;
			for byte in path.bytes() { write!(shim, "\\{byte:03}").unwrap(); }
			shim.push_str("\"}\n");
			shim.push_str(include_str!("../../tools/cross/velnosub-aegisub.lua"));
			let shim = CString::new(shim).unwrap();
			let mut buf = vec![0u8; 16384];
			let length = unsafe {
				velnosub_abi_list_macros(shim.as_ptr(), source.as_ptr(), buf.as_mut_ptr().cast(), buf.len() as c_int)
			};
			if length < 0 {
				return Err(last_error());
			}
			let names = String::from_utf8_lossy(&buf[..length as usize]).lines().map(str::to_owned).collect();
			#[cfg(target_os = "android")]
			let filters = {
				let length = unsafe {
					velnosub_abi_list_filters(shim.as_ptr(), source.as_ptr(), buf.as_mut_ptr().cast(), buf.len() as c_int)
				};
				if length < 0 { return Err(last_error()); }
				String::from_utf8_lossy(&buf[..length as usize]).lines().map(str::to_owned).collect()
			};
			Ok(LuaScript {
				source, names,
				#[cfg(target_os = "android")]
				filters,
			})
		})();
		match result {
			Ok(script) => {
				self.note = format!("{} makro yüklendi", script.names.len());
				self.lua_scripts.insert(path.to_owned(), script);
			}
			Err(error) => self.note = format!("Script yüklenemedi: {error}"),
		}
		self.lua_window = true;
	}

	#[cfg(any(windows, target_os = "android"))]
	fn import_lua_module(&mut self, filename: &str) {
		let result = (|| -> Result<(), String> {
			let namespace = self.module_name.trim();
			if !namespace.split('.').all(|part| !part.is_empty()
				&& part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')) {
				return Err("Geçerli bir Lua modül adı yaz".into());
			}
			let kind = std::path::Path::new(filename).extension().and_then(|extension| extension.to_str())
				.filter(|kind| matches!(*kind, "lua" | "moon")
					|| (cfg!(windows) && *kind == "dll")
					|| (cfg!(target_os = "android") && *kind == "so"))
				.ok_or("Bir .lua, .moon veya bu platforma uygun yerel kitaplık seç")?;
			let root = std::env::var_os("VELNOSUB_MODULE_DIR").ok_or("Modül dizini açılamadı")?;
			let target = std::path::PathBuf::from(root).join(format!("{}.{}", namespace.replace('.', "/"), kind));
			let parent = target.parent().unwrap();
			std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
			let mut input = std::fs::File::open(filename).map_err(|error| error.to_string())?;
			let mut out = std::fs::OpenOptions::new().create_new(true).write(true).open(&target)
				.map_err(|error| format!("{namespace}: {error}"))?;
			if let Err(error) = std::io::copy(&mut input, &mut out) {
				drop(out);
				let _ = std::fs::remove_file(&target);
				return Err(error.to_string());
			}
			Ok(())
		})();
		#[cfg(target_os = "android")]
		Self::remove_saf_stage(std::path::Path::new(filename));
		self.note = match result {
			Ok(()) => format!("{} modülü yüklendi", self.module_name.trim()),
			Err(error) => format!("Modül yüklenemedi: {error}"),
		};
	}

	fn lua_yonet(&mut self, ctx: &egui::Context) {
		enum Action {
			Macro(String, CString, String),
			#[cfg(target_os = "android")]
			Filter(CString, String),
			Reload(String),
			Remove(String),
		}
		let mut open = self.lua_window;
		if !open { return; }
		let mut action = None;
		pencereler::pencere(ctx, "Otomasyon", &mut open).vscroll(true).show(ctx, |ui| {
			if ui.button("Lua / MoonScript dosyası aç…").clicked() {
				self.tarayici_ac(SecimTur::Lua);
			}
			#[cfg(any(windows, target_os = "android"))]
			ui.collapsing("Lua modülü ekle", |ui| {
				ui.add(TextEdit::singleline(&mut self.module_name)
					.hint_text("Örnek modül adı: l0.DependencyControl"));
				if ui.add_enabled(!self.module_name.trim().is_empty(), egui::Button::new("Modül dosyasını seç…")).clicked() {
					#[cfg(target_os = "android")]
					self.android_belge_sec(AndroidBelge::LuaModule, 11, "", "");
					#[cfg(windows)]
					match crate::windows::file_dialog("Lua modülü seç", "Lua ve yerel modüller\0*.lua;*.moon;*.dll", None, None) {
						Ok(Some(path)) => self.import_lua_module(&path),
						Ok(None) => (),
						Err(error) => self.note = error,
					}
				}
			});
			if ui.button("Ana harf").clicked() {
				self.makro_uygula();
			}
			if ui.button("Karaoke şablonunu uygula").clicked() {
				let script = CString::new(include_str!("../../automation/autoload/kara-templater.lua")).unwrap();
				self.makro_calistir(&script, "Apply karaoke template", None);
			}
			#[cfg(target_os = "android")]
			if ui.button("Karaoke şablonuyla ASS dışa aktar…").clicked() {
				let script = CString::new(include_str!("../../automation/autoload/kara-templater.lua")).unwrap();
				self.filtreli_disari_aktar(&script, "Karaoke template");
			}

			for (path, script) in &self.lua_scripts {
				let display = std::path::Path::new(path).file_name()
					.and_then(|name| name.to_str()).unwrap_or(path);
				egui::CollapsingHeader::new(display).id_salt(path).default_open(true).show(ui, |ui| {
					for name in &script.names {
						if ui.button(name).clicked() {
							action = Some(Action::Macro(path.clone(), script.source.clone(), name.clone()));
						}
					}
					#[cfg(target_os = "android")]
					for filter in &script.filters {
						if ui.button(format!("{filter} ile ASS dışa aktar…")).clicked() {
							action = Some(Action::Filter(script.source.clone(), filter.clone()));
						}
					}
					ui.horizontal_wrapped(|ui| {
						if ui.button("Yeniden yükle").clicked() {
							action = Some(Action::Reload(path.clone()));
						}
						if ui.button("Scripti kaldır").clicked() {
							action = Some(Action::Remove(path.clone()));
						}
					});
				});
			}
			ui.label(&self.note);
		});
		self.lua_window = open;
		match action {
			Some(Action::Macro(path, source, name)) => self.makro_calistir(&source, &name, Some(&path)),
			#[cfg(target_os = "android")]
			Some(Action::Filter(source, filter)) => self.filtreli_disari_aktar(&source, &filter),
			Some(Action::Reload(path)) => self.lua_yukle(&path),
			Some(Action::Remove(path)) => { self.lua_scripts.remove(&path); }
			None => {}
		}
	}

	fn makro_uygula(&mut self) {
		let script = CString::new(include_str!("../../tools/cross/velnosub-demo-macro.lua")).unwrap();
		self.makro_calistir(&script, "Ana harf", None);
	}

	fn makro_calistir(&mut self, script: &CStr, name: &str, script_path: Option<&str>) {
		let selected = self.selected_rows();
		let active = self.secili.filter(|row| selected.contains(row)).or_else(|| selected.first().copied());
		let (Some(h), Some(row)) = (self.handle, active) else {
			self.note = "makro için bir satır seç".into();
			return;
		};
		use std::fmt::Write;
		let mut shim = String::from("aegisub.__mobile_context = { selected = {");
		for row in selected { write!(shim, "{},", row + 1).unwrap(); }
		shim.push_str("},");
		for (key, path) in [
			("script", script_path),
			("video_file", self.video.as_ref().map(|video| video.yol.as_str())),
			("audio_file", self.audio.as_ref().map(|audio| audio.path.as_str())),
		] {
			if let Some(path) = path {
				write!(shim, "{key}=\"").unwrap();
				for byte in path.bytes() { write!(shim, "\\{byte:03}").unwrap(); }
				shim.push_str("\",");
			}
		}
		if let Some(video) = &self.video {
			write!(shim, "position={},zoom={},ratio={},", video.frame, video.olcek_yuzdesi.unwrap_or(100),
				video.preview_ratio.unwrap_or(video.w as f32 / video.hgt as f32)).unwrap();
			for (key, values) in [
				("times", video.external_times.as_ref()),
				("keyframes", video.external_keys.as_ref()),
			] {
				if let Some(values) = values {
					write!(shim, "{key}={{").unwrap();
					for value in values { write!(shim, "{value},").unwrap(); }
					shim.push_str("},");
				}
			}
		}
		shim.push_str("}\n");
		shim.push_str(include_str!("../../tools/cross/velnosub-aegisub.lua"));
		let shim = CString::new(shim).unwrap();
		let Ok(macro_name) = CString::new(name) else { return };
		let path = CString::new(self.path.as_deref().unwrap_or("")).unwrap_or_default();
		let (mut token, mut result) = (-1, -1);
		let status = unsafe {
			velnosub_abi_macro_start(h, row as c_int, shim.as_ptr(), script.as_ptr(),
				macro_name.as_ptr(), path.as_ptr(), self.video.as_ref().map_or(-1, |v| v.handle),
				&mut token, &mut result)
		};
		self.macro_step(name, token, status, result);
	}

	fn macro_step(&mut self, name: &str, token: c_int, status: c_int, next: c_int) {
		match status {
			0 => {
				#[cfg(target_os = "android")]
				if let Some(mut export) = self.macro_export.take() {
					export.document = Some(next);
					if !export.path.is_file() {
						self.note = "Makro kaydedilecek dosyayı yazmadı".into();
						return;
					}
					let path = export.path.clone();
					let title = path.file_name().unwrap_or_default().to_string_lossy();
					self.android_belge_sec(AndroidBelge::MacroSave(export), 3, &path.to_string_lossy(), &title);
					return;
				}
				self.apply_macro_snapshot(name, next);
			}
			1 => match dialog_model(next) {
				Ok(dialog) => self.macro_form = Some(MacroForm { token, name: name.to_owned(), dialog }),
				Err(error) => {
					unsafe { velnosub_abi_macro_abort(token) };
					#[cfg(target_os = "android")]
					{ self.macro_export = None; }
					self.note = format!("Makro formu açılamadı: {error}");
				}
			},
			_ => {
				#[cfg(target_os = "android")]
				{ self.macro_export = None; }
				self.note = format!("Makro hatası: {}", last_error());
			}
		}
	}

	fn apply_macro_snapshot(&mut self, name: &str, next: c_int) {
		let Some(h) = self.handle else {
			unsafe { velnosub_abi_close(next) };
			return;
		};
		self.gecmise_ekle(h);
		self.handle = Some(next);
		unsafe { velnosub_abi_render_close(h) };
		self.son_an = None;
		self.oniz = Oniz::default();
		self.typeset = None;
		self.yerles();
		self.load_styles();
		self.note = format!("{name} makrosu uygulandı");
	}

	fn gecmiste_ilerle(&mut self, geri: bool) {
		let Some(h) = self.handle else { return };
		let (kaynak, hedef) = if geri {
			(&mut self.undo_s, &mut self.redo_s)
		} else {
			(&mut self.redo_s, &mut self.undo_s)
		};
		let Some(an) = kaynak.pop() else {
			self.note = "geçmişte başka adım yok".into();
			return;
		};
		unsafe { velnosub_abi_render_close(h) };
		hedef.push(HistoryEntry { handle: h, revision: self.current_revision });
		self.handle = Some(an.handle);
		self.current_revision = an.revision;
		self.son_an = None;
		self.yerles();
		self.load_styles();
		self.typeset = None;
		self.oniz = Oniz::default();
		self.secili = self.secili.filter(|&i| i < self.rows.len());
		self.note = if geri { "geri alındı" } else { "ileri alındı" }.into();
	}

	fn geri_al(&mut self) {
		self.gecmiste_ilerle(true);
		self.clear_grid_selection();
	}

	fn ileri_al(&mut self) {
		self.gecmiste_ilerle(false);
		self.clear_grid_selection();
	}

	// ---------------- P5.4 gece: satır ekle/sil --------------------------
	fn selected_rows(&self) -> Vec<usize> {
		if self.multi_select {
			self.marked_rows.iter().copied().filter(|&row| row < self.rows.len()).collect()
		} else {
			self.secili.into_iter().filter(|&row| row < self.rows.len()).collect()
		}
	}

	fn clear_grid_selection(&mut self) {
		self.multi_select = false;
		self.marked_rows.clear();
	}

	fn apply_row_batch(&mut self, rows: Vec<usize>, label: &str,
		edit: impl Fn(c_int, usize) -> Result<(), String>,
	) -> bool {
		if rows.is_empty() { return false; }
		let message = format!("{label} · {} satır", rows.len());
		self.apply_document_edit(&message, |draft| {
			for &row in rows.iter().rev() {
				edit(draft, row)?;
			}
			Ok(())
		})
	}

	fn apply_document_edit(&mut self, label: &str, edit: impl FnOnce(c_int) -> Result<(), String>) -> bool {
		let Some(h) = self.handle else { return false };
		let draft = self.anlik_al(h);
		if draft < 0 {
			self.note = last_error();
			return false;
		}
		if let Err(e) = edit(draft) {
			unsafe { velnosub_abi_close(draft) };
			self.note = format!("{label}: {e}");
			return false;
		}
		self.gecmise_ekle(h);
		self.handle = Some(draft);
		unsafe { velnosub_abi_render_close(h) };
		self.son_an = None;
		self.typeset = None;
		self.oniz = Oniz::default();
		self.yerles();
		self.note = label.into();
		true
	}

	fn toggle_selected_comments(&mut self) {
		let rows = self.selected_rows();
		let comment = rows.iter().any(|&row| !self.rows[row].yorum);
		self.apply_row_batch(rows, "Yorum durumu değiştirildi", |handle, row| {
			meta_set(handle, row, None, None, None, Some(comment), None)
		});
	}

	fn open_timing_processor(&mut self) {
		let styles = self.rows.iter().filter(|row| !row.yorum)
			.map(|row| (row.stil.clone(), true)).collect();
		self.timing_processor = Some(TimingProcessor {
			revision: self.current_revision,
			styles,
			selected_only: false,
			options: crate::timing_processor::Options { bias: 50, ..Default::default() },
		});
	}

	fn read_karaoke(&self, row: usize, selected: usize) -> Result<KaraokeDialog, String> {
		let handle = self.handle.ok_or("Önce bir altyazı aç")?;
		let len = unsafe { velnosub_abi_karaoke_read(handle, row as c_int, std::ptr::null_mut(), 0) };
		if len < 0 { return Err(last_error()); }
		let mut data = vec![0u8; len as usize + 1];
		let read = unsafe { velnosub_abi_karaoke_read(handle, row as c_int, data.as_mut_ptr().cast(), len + 1) };
		if read != len { return Err(last_error()); }
		let text = std::str::from_utf8(&data[..len as usize]).map_err(|error| error.to_string())?;
		let syllables = text.lines().map(|line| {
			let mut fields = line.splitn(3, '\t');
			let start: i32 = fields.next()?.parse().ok()?;
			let duration: i32 = fields.next()?.parse().ok()?;
			let text = fields.next()?.to_owned();
			Some(Syllable { start, end: start.checked_add(duration)?, text })
		}).collect::<Option<Vec<_>>>().ok_or("Hece zamanları okunamadı")?;
		let line_start = syllables.first().ok_or("Hece bulunamadı")?.start;
		let line_end = syllables.last().unwrap().end;
		let peaks = self.audio.as_ref().and_then(|audio| {
			let start = ms_ornek(i64::from(line_start), audio.rate);
			let end = ms_ornek(i64::from(line_end), audio.rate).min(audio.toplam);
			audio_peaks_cek(audio.handle, start, end - start, 240).ok()
		});
		let selected = selected.min(syllables.len() - 1);
		let boundary = syllables[selected].start;
		Ok(KaraokeDialog {
			row, revision: self.current_revision, syllables, selected, boundary,
			split_at: 1, drag_boundary: false, peaks,
		})
	}

	fn open_karaoke_dialog(&mut self) {
		let Some(row) = self.secili else { return };
		if self.belge_bicimi() == "srt" {
			self.note = "Karaoke etiketleri için altyazıyı ASS olarak aç".into();
			return;
		}
		match self.read_karaoke(row, 0) {
			Ok(state) => self.karaoke_dialog = Some(state),
			Err(error) => self.note = error,
		}
	}

	fn karaoke_window(&mut self, ctx: &egui::Context) {
		let Some(mut state) = self.karaoke_dialog.take() else { return };
		if state.revision != self.current_revision { return; }
		let mut open = true;
		let mut action = None;
		let mut play = false;
		pencereler::pencere(ctx, "Karaoke zamanlaması", &mut open).default_width(360.0).vscroll(true).show(ctx, |ui| {
			ui.label(format!("Satır {}", state.row + 1));
			let start = state.syllables[0].start;
			let end = state.syllables.last().unwrap().end;
			let duration = (end - start).max(1) as f32;
			let (response, painter) = ui.allocate_painter(egui::vec2(ui.available_width(), 92.0), egui::Sense::click_and_drag());
			let rect = response.rect;
			let x_at = |time: i32| rect.left() + (time - start) as f32 / duration * rect.width();
			painter.rect_filled(rect, 4, ui.visuals().extreme_bg_color);
			if let Some((lows, highs)) = &state.peaks {
				for (index, (&low, &high)) in lows.iter().zip(highs).enumerate() {
					let x = rect.left() + index as f32 * rect.width() / lows.len() as f32;
					let y = |value: i16| rect.center().y - f32::from(value) / 32768.0 * rect.height() * 0.45;
					painter.line_segment([egui::pos2(x, y(low)), egui::pos2(x, y(high))], ui.visuals().widgets.inactive.fg_stroke);
				}
			}
			if let Some(pointer) = response.interact_pointer_pos() {
				let fraction = ((pointer.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
				let ms = start + (fraction * duration).round() as i32;
				if response.drag_started() {
					state.drag_boundary = false;
					if let Some((index, nearest)) = state.syllables.iter().enumerate().skip(1)
						.min_by_key(|(_, syllable)| syllable.start.abs_diff(ms))
					{
						if (x_at(nearest.start) - pointer.x).abs() <= 24.0 {
							state.selected = index;
							state.split_at = 1;
							state.drag_boundary = true;
						}
					}
				}
				if response.dragged() && state.drag_boundary {
					let maximum = state.syllables[state.selected].end;
					let minimum = state.syllables[state.selected - 1].start;
					state.boundary = (((ms + 5) / 10) * 10).clamp(minimum, maximum);
				}
			}
			if response.drag_stopped() {
				state.drag_boundary = false;
			}
			for (index, syllable) in state.syllables.iter().enumerate() {
				let x = x_at(if index == state.selected { state.boundary } else { syllable.start });
				let stroke = if index == state.selected {
					egui::Stroke::new(3.0, ui.visuals().selection.bg_fill)
				} else { ui.visuals().widgets.active.fg_stroke };
				painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], stroke);
			}
			ui.horizontal_wrapped(|ui| {
				for (index, syllable) in state.syllables.iter().enumerate() {
					if ui.selectable_label(index == state.selected, format!("{} · {} ms", syllable.text, syllable.end - syllable.start)).clicked() {
						state.selected = index;
						state.boundary = syllable.start;
						state.split_at = 1;
					}
				}
			});
			let selected = &state.syllables[state.selected];
			let chars = selected.text.chars().count();
			if state.selected > 0 {
				ui.horizontal_wrapped(|ui| {
					ui.label("Hece başlangıcı");
					ui.add(egui::DragValue::new(&mut state.boundary)
						.range(state.syllables[state.selected - 1].start..=selected.end).suffix(" ms"));
					if ui.add_enabled(state.boundary != selected.start, egui::Button::new("Sınırı uygula")).clicked() {
						action = Some((3, state.boundary));
					}
				});
			}
			ui.horizontal_wrapped(|ui| {
				play = ui.add_enabled(self.audio.is_some(), egui::Button::new("Heceyi oynat")).clicked();
				if chars > 1 {
					ui.add(egui::DragValue::new(&mut state.split_at).range(1..=chars - 1));
					if ui.button("Karakterden sonra böl").clicked() {
						let byte = selected.text.char_indices().nth(state.split_at).unwrap().0;
						action = Some((1, byte as i32));
					}
				}
				if ui.add_enabled(state.selected > 0, egui::Button::new("Öncekiyle birleştir")).clicked() {
					action = Some((2, 0));
				}
				if ui.add_enabled(state.syllables.len() == 1, egui::Button::new("Sözcüklere böl")).clicked() {
					action = Some((0, 0));
				}
			});
		});
		if play {
			if let Some(mut audio) = self.audio.take() {
				let part = &state.syllables[state.selected];
				let start = ms_ornek(i64::from(part.start), audio.rate);
				let end = ms_ornek(i64::from(part.end), audio.rate);
				self.stop_timeline_playback();
				self.ses_oynat(&mut audio, start, end - start);
				self.audio = Some(audio);
			}
		}
		if let Some((operation, value)) = action {
			let KaraokeDialog { row, selected, .. } = state;
			self.karaoke_islem(row, operation, selected, value);
			if let Ok(updated) = self.read_karaoke(row, selected) {
				state = updated;
			}
		}
		if open { self.karaoke_dialog = Some(state); }
	}

	fn open_kanji_dialog(&mut self) {
		use unicode_segmentation::UnicodeSegmentation;
		let Some(target_row) = self.secili.filter(|_| self.rows.len() > 1) else {
			self.note = "Kaynak ve hedef için iki diyalog satırı gerekli".into();
			return;
		};
		let target = &self.rows[target_row];
		if self.belge_bicimi() == "srt" || target.yorum ||
			target.text.contains(['{', '}']) || target.text.trim().is_empty() {
			self.note = "Hedef olarak etiketsiz, boş olmayan bir ASS diyalogu seç".into();
			return;
		}
		let source_row = if target_row == 0 { 1 } else { target_row - 1 };
		self.kanji_dialog = Some(KanjiDialog {
			revision: self.current_revision, source_row, target_row,
			source: Vec::new(), target: target.text.graphemes(true).map(str::to_owned).collect(),
			matches: Vec::new(), source_count: 1, target_count: 1,
		});
	}

	fn kanji_window(&mut self, ctx: &egui::Context) {
		let Some(mut state) = self.kanji_dialog.take() else { return };
		if self.current_revision != state.revision { return; }
		let mut open = true;
		let mut apply = false;
		pencereler::pencere(ctx, "Kanji zaman aktarımı", &mut open)
			.default_width(360.0).vscroll(true).show(ctx, |ui| {
			ui.horizontal_wrapped(|ui| {
				ui.label("Kaynak satır");
				let mut row = state.source_row + 1;
				if ui.add(egui::DragValue::new(&mut row).range(1..=self.rows.len())).changed() {
					state.source_row = row - 1;
					state.source.clear();
					state.matches.clear();
				}
				if ui.add_enabled(state.source_row != state.target_row, egui::Button::new("Hece zamanlarını yükle")).clicked() {
					match self.read_karaoke(state.source_row, 0) {
						Ok(source) => {
							state.source = source.syllables;
							state.matches.clear();
							state.source_count = 1;
							state.target_count = 1;
						}
						Err(error) => self.note = error,
					}
				}
			});
			if state.source.is_empty() { return; }
			let (source, target) = state.matches.iter().fold((0, 0), |(a, b), (c, d)| (a + c, b + d));
			let remaining_source = state.source.len() - source;
			let remaining_target = state.target.len() - target;
			state.source_count = state.source_count.min(remaining_source);
			state.target_count = state.target_count.min(remaining_target);
			ui.label(format!("Hedef satır {} · {} / {} karakter", state.target_row + 1, target, state.target.len()));
			ui.label(state.source[source..].iter().map(|part| part.text.as_str()).collect::<Vec<_>>().join(" · "));
			ui.label(state.target[target..].concat());
			ui.horizontal_wrapped(|ui| {
				ui.label("Kaynak hece");
				ui.add(egui::DragValue::new(&mut state.source_count).range(0..=remaining_source));
				ui.label("Hedef karakter");
				ui.add(egui::DragValue::new(&mut state.target_count).range(0..=remaining_target));
			});
			ui.horizontal_wrapped(|ui| {
				if ui.add_enabled(remaining_source > 0 && remaining_target > 0, egui::Button::new("Otomatik eşleştir")).clicked() {
					if let (Some(h), Ok(suffix)) = (self.handle, CString::new(state.target[target..].concat())) {
						let (mut source_length, mut target_length) = (0, 0);
						if unsafe { velnosub_abi_kanji_match(h, state.source_row as c_int, source as c_int, suffix.as_ptr(),
							&mut source_length, &mut target_length) } == 0 {
							state.source_count = (source_length as usize).min(remaining_source);
							state.target_count = (target_length as usize).min(remaining_target);
						} else { self.note = last_error(); }
					}
				}
				if ui.add_enabled(state.source_count + state.target_count > 0, egui::Button::new("Eşleştir")).clicked() {
					state.matches.push((state.source_count, state.target_count));
					state.source_count = 1;
					state.target_count = 1;
				}
				if ui.add_enabled(!state.matches.is_empty(), egui::Button::new("Son eşleşmeyi geri al")).clicked() {
					if let Some((a, b)) = state.matches.pop() {
						state.source_count = a;
						state.target_count = b;
					}
				}
				apply = ui.add_enabled(remaining_source == 0 && remaining_target == 0, egui::Button::new("Hedefe uygula")).clicked();
			});
			ui.label(&self.note);
		});
		if apply {
			let mut text = String::new();
			let (mut source, mut target) = (0, 0);
			for &(source_count, target_count) in &state.matches {
				let duration: i64 = state.source[source..source + source_count].iter()
					.map(|part| i64::from(part.end) - i64::from(part.start)).sum();
				text.push_str(&format!("{{\\k{}}}", duration / 10));
				text.push_str(&state.target[target..target + target_count].concat());
				source += source_count;
				target += target_count;
			}
			if self.apply_row_batch(vec![state.target_row], "Kanji zamanları aktarıldı", |handle, row| {
				edit_line(handle, row, &text)
			}) { return; }
		}
		if open { self.kanji_dialog = Some(state); }
	}

	fn timing_processor_window(&mut self, ctx: &egui::Context) {
		let Some(mut state) = self.timing_processor.take() else { return };
		if self.current_revision != state.revision { return; }
		let mut open = true;
		let mut apply = false;
		pencereler::pencere(ctx, "Zamanlamayı düzelt", &mut open).vscroll(true).show(ctx, |ui| {
			ui.checkbox(&mut state.selected_only, "Yalnız seçili satırlar");
			ui.label("Uygulanacak stiller");
			ui.horizontal_wrapped(|ui| {
				for (style, enabled) in &mut state.styles {
					ui.checkbox(enabled, style.as_str());
				}
			});
			let options = &mut state.options;
			let field = |ui: &mut egui::Ui, label: &str, value: &mut i64| {
				ui.horizontal(|ui| {
					ui.label(label);
					ui.add(egui::DragValue::new(value).range(0..=60_000).suffix(" ms"));
				});
			};
			field(ui, "Başlangıcı uzat", &mut options.lead_in);
			field(ui, "Bitişi uzat", &mut options.lead_out);
			field(ui, "Kapatılacak boşluk", &mut options.gap);
			field(ui, "Düzeltilecek çakışma", &mut options.overlap);
			ui.add(egui::Slider::new(&mut options.bias, 0..=100).text("Birleşim konumu (%)"));
			ui.add_enabled_ui(self.video.as_ref().is_some_and(|video| !video.keyframes().is_empty()), |ui| {
				ui.label("Ana kareye oturtma");
				field(ui, "Başlangıç ana kareden önce", &mut options.start_before_key);
				field(ui, "Başlangıç ana kareden sonra", &mut options.start_after_key);
				field(ui, "Bitiş ana kareden önce", &mut options.end_before_key);
				field(ui, "Bitiş ana kareden sonra", &mut options.end_after_key);
			});
			apply = ui.add_enabled(state.styles.values().any(|&enabled| enabled), egui::Button::new("Uygula")).clicked();
		});
		if apply {
			self.apply_timing_processor(&state);
		} else if open {
			self.timing_processor = Some(state);
		}
	}

	fn apply_timing_processor(&mut self, state: &TimingProcessor) {
		let indices = if state.selected_only { self.selected_rows() } else { (0..self.rows.len()).collect() };
		let mut lines = Vec::new();
		for index in indices {
			let row = &self.rows[index];
			if row.yorum || !state.styles.get(&row.stil).copied().unwrap_or(false) { continue; }
			let (Ok(start), Ok(end)) = (ass_ms(&row.bas), ass_ms(&row.son)) else {
				self.note = format!("{} numaralı satırın zamanı geçersiz", index + 1);
				return;
			};
			if end < start {
				self.note = format!("{} numaralı satırın bitişi başlangıcından önce", index + 1);
				return;
			}
			lines.push((index, [start, end]));
		}
		let original: std::collections::BTreeMap<_, _> = lines.iter().copied().collect();
		let keys: Vec<i64> = self.video.as_ref().map(|video| {
			video.keyframes().iter().map(|&frame| i64::from(video.kare_zamani(frame))).collect()
		}).unwrap_or_default();
		crate::timing_processor::process(&mut lines, state.options, &keys);
		let changes: std::collections::BTreeMap<_, _> = lines.into_iter()
			.filter(|(index, times)| original[index] != *times).collect();
		if changes.is_empty() {
			self.note = "Düzeltilecek zaman bulunamadı".into();
			return;
		}
		self.apply_row_batch(changes.keys().copied().collect(), "Zamanlama düzeltildi", |handle, row| {
			let [start, end] = changes[&row];
			times_set(handle, row, start, end)
		});
	}

	// ---------------- P5.4 gece: paylaşımlı diyalog pencereleri ---------
	// masaüstü + mobil aynı; Ayarlar penceresi de buraya taşındı
	/// P5.5: tarayıcıyı istenen türle açar
	fn tarayici_ac(&mut self, tur: SecimTur) {
		#[cfg(target_os = "android")]
		{
			let kind = match tur {
				SecimTur::Altyazi => 0,
				SecimTur::Video => 1,
				SecimTur::Ses => 2,
				SecimTur::Lua => 4,
				SecimTur::Font => 5,
				SecimTur::Timecodes => 6,
				SecimTur::Keyframes => 7,
				SecimTur::DictionaryRules => 8,
				SecimTur::DictionaryWords => 9,
				SecimTur::StilBetigi | SecimTur::Ek | SecimTur::CizimArka | SecimTur::EsAnlam => 0,
			};
			self.android_belge_sec(AndroidBelge::Ac(tur), kind, "", "");
		}
		#[cfg(windows)]
		{
			let mut browser = Tarayici::yeni();
			browser.tur = tur;
			let filter = format!("Desteklenen dosyalar\0{}\0Tüm dosyalar\0*.*",
				browser.uzantilar().iter().map(|extension| format!("*.{extension}"))
					.collect::<Vec<_>>().join(";"));
			let directory = self.path.as_deref().and_then(|path| std::path::Path::new(path).parent());
			match crate::windows::file_dialog("Dosya aç", &filter, None, directory) {
				Ok(Some(path)) => self.secilen_dosya(tur, &path),
				Ok(None) => (),
				Err(error) => self.note = error,
			}
		}
		#[cfg(not(any(windows, target_os = "android")))]
		{
			self.tarayici = Tarayici {
				acik: true,
				tur,
				yol: std::env::current_dir().unwrap_or_else(|_| ".".into()),
				secili: None,
				hata: None,
			};
		}
	}

	/// P5.5: tarayıcı penceresi (diyaloglar'dan çizilir — iki yüzeyde ortak)
	fn tarayici_pencere(&mut self, ui: &mut egui::Ui) {
		if !self.tarayici.acik {
			return;
		}
		let mut ap = self.tarayici.acik;
		let mut selected = false;
		egui::Window::new("Dosya seç")
			.open(&mut ap)
			.resizable(true)
			.default_width(430.0)
			.default_height(370.0)
			.show(ui.ctx(), |p| {
				p.horizontal(|h| {
					// hızlı köprüler
					for (ad, ks) in [
						("Ana", "/storage/emulated/0"),
						("Download", "/storage/emulated/0/Download"),
						("Filmler", "/storage/emulated/0/Movies"),
						("Müzik", "/storage/emulated/0/Music"),
						("DCIM", "/storage/emulated/0/DCIM"),
					] {
						if h.small_button(ad).clicked() {
							self.tarayici.yol = std::path::PathBuf::from(ks);
							self.tarayici.secili = None;
							self.tarayici.hata = None;
						}
					}
					if h.button("yukarı").clicked() {
						self.tarayici.yol.pop();
						self.tarayici.secili = None;
					}
				});
				p.label(
					RichText::new(self.tarayici.yol.display().to_string())
						.weak()
						.size(11.0),
				);
				p.add_space(2.0);
				let uz = self.tarayici.uzantilar();
				let mut girdiler: Vec<(std::path::PathBuf, bool)> = Vec::new();
				match std::fs::read_dir(&self.tarayici.yol) {
					Ok(gk) => {
						for g in gk.flatten() {
							girdiler.push((g.path(), g.path().is_dir()));
						}
					}
					Err(e) => {
						self.tarayici.hata = Some(format!(
							"{} okunamadı: {}",
							self.tarayici.yol.display(),
							e
						));
					}
				}
				girdiler.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
				egui::ScrollArea::vertical().show(p, |s| {
					for (yolq, dizin) in &girdiler {
						let ad = yolq
							.file_name()
							.map(|f| f.to_string_lossy().into_owned())
							.unwrap_or_else(|| yolq.display().to_string());
						if *dizin {
							if s.button(RichText::new(format!("{}/", ad)).strong())
								.clicked()
							{
								self.tarayici.yol = yolq.clone();
								self.tarayici.secili = None;
							}
						} else {
							let uyum = yolq
								.extension()
								.and_then(|x| x.to_str())
								.is_some_and(|x| uz.contains(&x.to_ascii_lowercase().as_str()));
							if uyum {
								if s.button(ad.clone()).clicked() {
									self.tarayici.secili =
										Some(yolq.to_string_lossy().into_owned());
								}
							} else {
								s.label(RichText::new(ad).weak().size(11.0));
							}
						}
					}
				});
				p.add_space(3.0);
				let tur_ad = match self.tarayici.tur {
					SecimTur::EsAnlam => "eşanlamlılar sözlüğü",
					SecimTur::Altyazi => "AÇ (altyazı)",
					SecimTur::Video => "AÇ (video)",
					SecimTur::Ses => "AÇ (ses)",
					SecimTur::Lua => "YÜKLE (script)",
					SecimTur::Font => "EKLE (font)",
					SecimTur::Timecodes | SecimTur::Keyframes |
					SecimTur::DictionaryRules | SecimTur::DictionaryWords |
					SecimTur::StilBetigi | SecimTur::Ek | SecimTur::CizimArka => "Aç",
				};
				p.horizontal(|h| {
					if h.add(
						egui::Button::new(tur_ad).min_size(egui::vec2(120.0, 36.0)),
					)
					.clicked()
					{
						if let Some(yolc) = self.tarayici.secili.clone() {
							self.secilen_dosya(self.tarayici.tur, &yolc);
							selected = true;
						} else {
							self.tarayici.hata = Some("önce listeden dosya seç".into());
						}
					}
					if let Some(ht) = &self.tarayici.hata {
						h.label(RichText::new(ht.clone()).color(egui::Color32::ORANGE).size(12.0));
					}
				});
			});
		self.tarayici.acik = ap && !selected;
	}

	fn diyaloglar(&mut self, ui: &mut egui::Ui) {
		self.tarayici_pencere(ui);
		self.timing_processor_window(ui.ctx());
		self.karaoke_window(ui.ctx());
		self.kanji_window(ui.ctx());
		self.resample_window(ui.ctx());
		self.stil_penceresi(ui);
		self.font_collector_window(ui.ctx());
		self.ek_pencereler(ui.ctx());
	}

	/// P8.1: seçili satırın baş/bitişini video kare ızgarasına oturt
	/// (Aegisub Timing menüsü karşılığı → kare = round(ms·fps/1000)).
	fn kareye_oturt(&mut self, bas: bool, son: bool) {
		let Some(h) = self.handle else {
			self.note = "kareye oturt: dosya yok".into();
			return;
		};
		let Some(video) = self.video.as_ref() else {
			self.note = "kareye oturt: video yok".into();
			return;
		};
		let Some(i) = self.secili else {
			self.note = "kareye oturt: satır seç".into();
			return;
		};
		let Some(sat) = self.rows.get(i) else {
			return;
		};
		let mb = ass_ms(&sat.bas).unwrap_or(0);
		let ms = ass_ms(&sat.son).unwrap_or(0);
		let yb = if bas { video.en_yakin_kare_zamani(mb) } else { mb };
		let ys = if son { video.en_yakin_kare_zamani(ms) } else { ms };
		if ys <= yb {
			self.note = "kareye oturt: geçersiz süre".into();
			return;
		}
		if !self.an_tut(None) { return; }
		match times_set(h, i, yb, ys) {
			Ok(()) => {
				self.yerles();
				self.note = format!("kareye oturtuldu: {yb}–{ys} ms");
			}
			Err(e) => self.note = format!("kareye oturt: {e}"),
		}
	}

	/// P8.1: tam stil yöneticisi — liste + 13 hücrenin tamamı (Aegisub
	/// Stil Yöneticisi portu). Her alan değişimi style_write hattına girer.
	fn stil_penceresi(&mut self, ui: &mut egui::Ui) {
		if !self.stil_win {
			return;
		}
		let mut acik = self.stil_win;
		let mut sec = self.stil_sec;
		let h = self.handle;
		let ekran = ui.ctx().content_rect();
		let (dar, boy) = (ekran.width() < 660.0, (ekran.height() - 220.0).max(160.0));
		pencereler::pencere(ui.ctx(), "Stil Yöneticisi", &mut acik)
			.default_width(640.0_f32.min(ekran.width() - 24.0))
			.resizable(true)
			.show(ui.ctx(), |su| {
				self.style_catalog_controls(su, sec);
				let sutunlar = |sat: &mut egui::Ui| {
					sat.vertical(|v| {
						v.set_min_width(170.0);
						v.label(
							RichText::new(format!("{} stiller", ikon::SUBTITLES))
								.strong(),
						);
						egui::ScrollArea::vertical()
							.max_height(320.0)
							.show(v, |sv| {
								for (i, sr) in
									self.stiller.iter().enumerate()
								{
									if sv.selectable_label(
										i == sec,
										format!("{} {}", ikon::PALETTE, sr.name),
									)
									.clicked()
									{
										sec = i;
									}
								}
							});
						v.add_space(4.0);
						self.stil_sira_dugmeleri(v, &mut sec);
						v.horizontal_wrapped(|b| {
							if b.button(format!("{} yeni", ikon::ADD)).clicked() {
								if let Some(hh) = h {
									let ad = format!(
										"Yeni Stil {}",
										self.stiller.len() + 1
									);
									if let Ok(c) = CString::new(ad) {
									if !self.an_tut(None) { return; }
										let rc = unsafe {
											velnosub_abi_style_add(hh, c.as_ptr())
										};
										if rc >= 0 {
											self.load_styles();
											sec = rc as usize;
											self.note = "yeni stil eklendi".into();
										} else {
											self.note = format!(
												"stil eklenemedi: {}",
												last_error()
											);
										}
									}
								}
							}
							if b.button(format!("{} kopyala", ikon::COPY)).clicked() {
								if let (Some(hh), Some(s0)) =
									(h, self.stiller.get(sec).cloned())
								{
									let ad = format!("{} kopya", s0.name);
									if let Ok(c) = CString::new(ad.clone()) {
									if !self.an_tut(None) { return; }
										let rc = unsafe {
											velnosub_abi_style_add(hh, c.as_ptr())
										};
										if rc >= 0 {
											let mut hc = stil_hucreleri(&s0);
											hc[0] = ad;
											let metin = hc.join("|");
											if let Ok(cm) = CString::new(metin) {
												unsafe {
													velnosub_abi_style_write(
														hh, rc, cm.as_ptr(),
													)
												};
											}
											self.load_styles();
											sec = rc as usize;
											self.note = "stil kopyalandı".into();
										} else {
											self.note = format!(
												"kopya eklenemedi: {}",
												last_error()
											);
										}
									}
								}
							}
							if b.button(format!("{} sil", ikon::DELETE)).clicked() {
								if let Some(hh) = h {
									if !self.an_tut(None) { return; }
									let rc = unsafe {
										velnosub_abi_style_delete(
											hh, sec as c_int,
										)
									};
									if rc == 0 {
										self.load_styles();
										sec = sec.saturating_sub(1);
										self.note = "stil silindi".into();
									} else {
										self.note = format!(
											"stil silinemedi: {}",
											last_error()
										);
									}
								}
							}
						});
					});
					sat.separator();
					sat.vertical(|v| {
						let Some(s0) = self.stiller.get(sec).cloned() else {
							v.label("stil seç");
							return;
						};
						let mut ad = s0.name.clone();
						v.horizontal_wrapped(|r| {
							r.label(format!("{} ad", ikon::TEXT));
							if r.add(
								TextEdit::singleline(&mut ad)
									.desired_width(180.0),
							)
							.lost_focus()
								&& ad != s0.name
								&& !ad.trim().is_empty()
							{
								self.stil_alan_yaz(sec, 0, ad.clone());
							}
						});
						let mut font = s0.font.clone();
						v.horizontal_wrapped(|r| {
							r.label("font");
							if r.add(
								TextEdit::singleline(&mut font)
									.desired_width(180.0),
							)
							.lost_focus()
								&& font != s0.font
								&& !font.trim().is_empty()
							{
								self.stil_alan_yaz(sec, 1, font.clone());
							}
						});
						let mut boy = s0.size;
						v.horizontal_wrapped(|r| {
							r.label("boyut");
							if r.add(
								egui::DragValue::new(&mut boy)
									.speed(0.5)
									.range(2.0f64..=9999.0)
									.suffix(" pts"),
							)
							.changed()
							{
								self.stil_alan_yaz(
									sec,
									2,
									format!("{}", boy),
								);
							}
						});
						v.horizontal_wrapped(|r| {
							r.label("renkler:");
							for (etiket, hucre, kaynak) in [
								("ana", 3usize, &s0.primary),
								("ikincil", 4, &s0.secondary),
								("kontur", 5, &s0.outline),
								("gölge", 6, &s0.shadow),
							] {
								let mut c = ass_to_color32(kaynak)
									.unwrap_or(Color32::WHITE);
								if r.color_edit_button_srgba(&mut c)
									.changed()
								{
									self.stil_alan_yaz(
										sec,
										hucre,
										color32_to_ass(c),
									);
								}
								r.label(RichText::new(etiket).size(10.0));
							}
						});
						let bay: Vec<bool> = s0
							.flags
							.split(',')
							.map(|b| b.trim() == "1")
							.collect();
						let mut kb = *bay.first().unwrap_or(&false);
						let mut ki = *bay.get(1).unwrap_or(&false);
						let mut ku = *bay.get(2).unwrap_or(&false);
						let mut ks = *bay.get(3).unwrap_or(&false);
						v.horizontal_wrapped(|r| {
							r.label("biçim:");
							let degisti = r
								.checkbox(
									&mut kb,
									format!("{} kalın", ikon::BOLD),
								)
								.changed()
								| r.checkbox(
									&mut ki,
									format!("{} italik", ikon::ITALIC),
								)
								.changed()
								| r.checkbox(
									&mut ku,
									format!("{} altçizgi", ikon::UNDERLINE),
								)
								.changed()
								| r.checkbox(
									&mut ks,
									format!("{} üstçizgi", ikon::STRIKE),
								)
								.changed();
							if degisti {
								let f = format!(
									"{},{},{},{}",
									kb as u8,
									ki as u8,
									ku as u8,
									ks as u8
								);
								self.stil_alan_yaz(sec, 7, f);
							}
						});
						v.horizontal_wrapped(|r| {
							r.label("hizalama");
							let mut hz = s0.alignment;
							egui::ComboBox::from_id_salt("stil_hiza")
								.selected_text(hiza_ad(hz))
								.show_ui(r, |cb| {
									for i in 1..=9 {
										cb.selectable_value(
											&mut hz,
											i,
											hiza_ad(i),
										);
									}
								});
							if hz != s0.alignment {
								self.stil_alan_yaz(
									sec,
									8,
									hz.to_string(),
								);
							}
						});
						let mar: Vec<i32> = s0
							.margins
							.split(',')
							.map(|x| x.trim().parse().unwrap_or(0))
							.collect();
						let mut ml = *mar.first().unwrap_or(&0);
						let mut mr = *mar.get(1).unwrap_or(&0);
						let mut mv = *mar.get(2).unwrap_or(&0);
						v.horizontal_wrapped(|r| {
							r.label("kenar L/R/D");
							let d = r
								.add(
									egui::DragValue::new(&mut ml)
										.range(0..=9999),
								)
								.changed()
								| r.add(
									egui::DragValue::new(&mut mr)
										.range(0..=9999),
								)
								.changed()
								| r.add(
									egui::DragValue::new(&mut mv)
										.range(0..=9999),
								)
								.changed();
							if d {
								self.stil_alan_yaz(
									sec,
									9,
									format!("{ml},{mr},{mv}"),
								);
							}
						});
						let ol: Vec<f64> = s0
							.scale
							.split(',')
							.map(|x| x.trim().parse().unwrap_or(100.0))
							.collect();
						let mut ox = *ol.first().unwrap_or(&100.0);
						let mut oy = *ol.get(1).unwrap_or(&100.0);
						let mut hr = *ol.get(2).unwrap_or(&0.0);
						let mut ac = *ol.get(3).unwrap_or(&0.0);
						v.horizontal_wrapped(|r| {
							r.label("ölçek/boşluk/açı");
							let d = r
								.add(
									egui::DragValue::new(&mut ox)
										.speed(1.0)
										.range(1.0..=1000.0)
										.suffix("%x"),
								)
								.changed()
								| r.add(
									egui::DragValue::new(&mut oy)
										.speed(1.0)
										.range(1.0..=1000.0)
										.suffix("%y"),
								)
								.changed()
								| r.add(
									egui::DragValue::new(&mut hr)
										.speed(0.2)
										.range(-99.0..=99.0),
								)
								.changed()
								| r.add(
									egui::DragValue::new(&mut ac)
										.speed(0.5)
										.suffix("°"),
								)
								.changed();
							if d {
								self.stil_alan_yaz(
									sec,
									11,
									format!("{ox},{oy},{hr},{ac}"),
								);
							}
						});
						let ke: Vec<f64> = s0
							.edge
							.split(',')
							.map(|x| x.trim().parse().unwrap_or(0.0))
							.collect();
						let mut kst = ke.first().copied().unwrap_or(1.0).max(1.0);
						let mut kg = *ke.get(1).unwrap_or(&2.0);
						let mut gg = *ke.get(2).unwrap_or(&2.0);
						v.horizontal_wrapped(|r| {
							r.label("kenarlık");
							let d = r
								.add(
									egui::DragValue::new(&mut kst)
										.range(1..=3),
								)
								.changed()
								| r.add(
									egui::DragValue::new(&mut kg)
										.speed(0.2)
										.range(0.0..=99.0)
										.prefix("k "),
								)
								.changed()
								| r.add(
									egui::DragValue::new(&mut gg)
										.speed(0.2)
										.range(0.0..=99.0)
										.prefix("g "),
								)
								.changed();
							if d {
								self.stil_alan_yaz(
									sec,
									12,
									format!("{kst},{kg},{gg}"),
								);
							}
						});
						v.horizontal_wrapped(|r| {
							r.label("kodlama");
							let mut kod = s0.encoding;
							if r.add(
								egui::DragValue::new(&mut kod)
									.range(0..=255),
							)
							.changed()
							{
								self.stil_alan_yaz(
									sec,
									10,
									kod.to_string(),
								);
							}
						});
					});
				};
				// Telefonda iki sütun yan yana sığmaz.
				if dar {
					egui::ScrollArea::vertical().max_height(boy).min_scrolled_height(boy).show(su, |s| s.vertical(sutunlar));
				} else {
					su.horizontal(sutunlar);
				}
			});
		self.stil_win = acik;
		if self.stiller.is_empty() {
			self.stil_sec = 0;
		} else {
			self.stil_sec = sec.min(self.stiller.len() - 1);
		}
	}

	fn style_catalog_controls(&mut self, ui: &mut egui::Ui, style_index: usize) {
		let style = self.stiller.get(style_index).map(|style| style.name.clone());
		if ui.add_enabled(style.is_some() && !self.selected_rows().is_empty(),
			egui::Button::new("Stili seçili altyazı satırlarına uygula")).clicked() {
			if let Some(style) = style {
				let rows = self.selected_rows().into_iter()
					.filter(|&row| self.rows[row].stil != style).collect();
				self.apply_row_batch(rows, "Stil uygulandı", |handle, row| {
					meta_set(handle, row, Some(&style), None, None, None, None)
				});
			}
		}
		let path = ayar_yolu();
		let root = std::path::Path::new(&path).parent().unwrap_or_else(|| std::path::Path::new("."))
			.join("catalog");
		ui.collapsing("Stil depoları", |ui| {
			let saved = std::fs::read_dir(&root).ok().into_iter().flatten().flatten();
			let mut names: Vec<_> = saved.filter_map(|entry| {
				let path = entry.path();
				if path.extension()?.to_str()? != "sty" { return None; }
				path.file_stem()?.to_str().map(str::to_owned)
			}).collect();
			names.sort_unstable();
			ui.horizontal_wrapped(|ui| {
				egui::ComboBox::from_id_salt("style-catalog")
					.selected_text(&self.catalog_name).show_ui(ui, |ui| {
						for name in names {
							ui.selectable_value(&mut self.catalog_name, name.clone(), name);
						}
					});
				ui.add(TextEdit::singleline(&mut self.catalog_name).hint_text("Yeni depo adı")
					.desired_width(120.0));
			});
			let name = self.catalog_name.trim();
			let valid = !name.is_empty() && name.chars().count() <= 64
				&& name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
			if !valid { return; }
			let filename = root.join(format!("{name}.sty"));
			let Ok(path) = CString::new(filename.as_os_str().as_encoded_bytes()) else { return };
			ui.horizontal_wrapped(|ui| {
				let store = ui.add_enabled(self.stiller.get(style_index).is_some(),
					egui::Button::new("Seçili stili depoya kopyala")).clicked();
				if let Some(handle) = self.handle.filter(|_| store) {
					self.note = if unsafe { velnosub_abi_catalog_store(handle, style_index as c_int, path.as_ptr()) } == 0 {
						"Stil depoya kopyalandı".into()
					} else { last_error() };
				}
				if ui.add_enabled(filename.is_file(), egui::Button::new("Depodaki stilleri içe aktar")).clicked() {
					if self.apply_document_edit("Depodaki stiller içe aktarıldı", |draft| {
						if unsafe { velnosub_abi_catalog_import(draft, path.as_ptr()) } == 0 { Ok(()) }
						else { Err(last_error()) }
					}) {
						self.load_styles();
					}
				}
			});
		});
	}

	/// P8.1: tek stil hücresini yaz + listeyi tazele.
	fn stil_alan_yaz(&mut self, idx: usize, alan: usize, deger: String) {
		let Some(h) = self.handle else {
			self.note = "stil: açık dosya yok".into();
			return;
		};
		if !self.an_tut(None) { return; }
		match stil_yaz(h, idx as c_int, |hc| {
			if let Some(hucre) = hc.get_mut(alan) {
				*hucre = deger;
			}
		}) {
			Ok(()) => self.load_styles(),
			Err(e) => self.note = format!("stil yazılamadı: {e}"),
		}
	}

	fn load(&mut self, path: &str) -> Result<(), String> {
		if INIT_OK.get().copied().unwrap_or(false) && self.kapsayici_mi(path) && std::path::Path::new(path).is_file() {
			self.kapsayicidan_ac(path);
			return Ok(());
		}
		self.load_adiyla(path, path)
	}

	/// `dosya`yı okur, belgeyi `path` adıyla gösterir (MKV'den çıkarılan altyazı).
	fn load_adiyla(&mut self, dosya: &str, path: &str) -> Result<(), String> {
		if !INIT_OK.get().copied().unwrap_or(false) {
			return Err("init olmadı (config yolu?)".into());
		}
		if !std::fs::metadata(dosya).map_err(|error| error.to_string())?.is_file() {
			return Err("Altyazı yolu bir dosya değil".into());
		}
		let in_c = CString::new(dosya).map_err(|e| e.to_string())?;
		let encoding = CString::new(if dosya == path { self.subtitle_encoding } else { "UTF-8" }).unwrap();
		let h = document_io_result(
			unsafe { velnosub_ui_open_document(in_c.as_ptr(), encoding.as_ptr()) },
			"Altyazı dosyası okunamadı",
		)?;
		let ev = unsafe { velnosub_abi_event_count(h) };
		if ev < 0 {
			let e = last_error();
			unsafe { velnosub_abi_close(h) };
			return Err(e);
		}
		let st = unsafe { velnosub_abi_style_count(h) };
		self.activate_document(h, Some(path));
		let ad = std::path::Path::new(path).file_name().unwrap_or_default().to_string_lossy();
		self.note = format!("{ad} — {ev} satır, {st} stil");
		// Aegisub gibi ilk Kaydet açılan dosyanın üzerine yazar. ASS dışındaki
		// biçimler bilgi kaybettirebileceğinden yer sormaya devam eder.
		// Android'de `path` seçilen belgenin kopyasıdır; Java tarafı ondan asıl belgeyi bulur.
		let yazilabilir = if cfg!(target_os = "android") { android_kopyasi(path) } else { !self.onbellekte(path) };
		if self.belge_bicimi() == "ass" && yazilabilir
			&& path.to_ascii_lowercase().ends_with(".ass") && !path.ends_with(".AUTOSAVE.ass") {
			self.save_path = Some(path.to_owned());
		}
		self.belge_acildi(path);
		Ok(())
	}

	fn request_new_document(&mut self) {
		if self.belge_degisti() {
			self.bekleyen_belge = Some(PendingDocumentAction::New);
		} else {
			self.new_document();
		}
	}

	fn new_document(&mut self) {
		let handle = unsafe { velnosub_abi_new_document() };
		if handle < 0 {
			self.note = format!("Yeni altyazı oluşturulamadı: {}", last_error());
			return;
		}
		self.activate_document(handle, None);
		self.note = "Yeni altyazı".into();
	}

	fn activate_document(&mut self, h: c_int, path: Option<&str>) {
		if let Some(onceki) = self.handle.replace(h) {
			unsafe { velnosub_abi_close(onceki) };
		}
		self.ilk_kimlik.clear();
		self.yerles();
		self.source_rows = self.rows.iter().map(|row| (row.id, row.text.clone())).collect();
		self.secili = None;
		self.ek.son_aktif = None;
		self.ek.grid_surukle = None;
		self.clear_grid_selection();
		self.misspelling = None;
		self.translation = None;
		self.son_an = None;
		self.typeset = None;
		self.oniz = Oniz::default();
		Self::gecmisi_temizle(&mut self.undo_s);
		Self::gecmisi_temizle(&mut self.redo_s);
		if path.is_none() || self.path.as_deref() != path {
			self.save_path = None;
			#[cfg(target_os = "android")]
			if let Some(snapshot) = self.android_saved_snapshot.take() {
				Self::remove_saf_stage(&snapshot);
			}
		}
		self.path = path.map(str::to_owned);
		self.current_revision = 0;
		self.saved_revision = 0;
		self.next_revision = 1;
		self.load_styles();
	}

	/// P4.5: stilleri ABI dizgesinden ayıkla; load/yeniden-aç sonrası taze.
	fn load_styles(&mut self) {
		self.stiller.clear();
		let Some(h) = self.handle else {
			return;
		};
		let st = unsafe { velnosub_abi_style_count(h) };
		if st <= 0 {
			return;
		}
		for i in 0..st {
			let Ok(t) = style_of(h, i) else {
				continue;
			};
			let p: Vec<&str> = t.split('|').collect();
			if p.len() < 13 {
				continue;
			}
			self.stiller.push(StyleRow {
				name: p[0].into(),
				font: p[1].into(),
				size: p[2].parse().unwrap_or(0.0),
				primary: p[3].into(),
				secondary: p[4].into(),
				outline: p[5].into(),
				shadow: p[6].into(),
				flags: p[7].into(),
				alignment: p[8].parse().unwrap_or(0),
				margins: p[9].into(),
				encoding: p[10].parse().unwrap_or(0),
				scale: p[11].into(),
				edge: p[12].into(),
			});
		}
	}

	fn belge_ac(&mut self, path: &str) -> Result<(), String> {
		if self.belge_degisti() {
			self.bekleyen_belge = Some(PendingDocumentAction::Open(path.to_owned()));
			return Ok(());
		}
		self.load(path)
	}

	fn kaydet(&mut self) {
		if let Some(path) = self.save_path.clone() {
			#[cfg(target_os = "android")]
			self.android_uzerine_yaz(path);
			#[cfg(not(target_os = "android"))]
			self.save_to(&path);
			return;
		}
		self.kayit_yeri_sec();
	}

	fn belge_bicimi(&self) -> &'static str {
		let extension = self.path.as_deref()
			.and_then(|path| std::path::Path::new(path).extension())
			.and_then(|extension| extension.to_str());
		if extension.is_some_and(|extension| extension.eq_ignore_ascii_case("srt")) {
			"srt"
		} else {
			"ass"
		}
	}

	fn kayit_yeri_sec(&mut self) {
		self.kayit_bicimi(self.belge_bicimi(), false);
	}

	fn kayit_bicimi(&mut self, format: &str, _export_only: bool) {
		let varsayilan = self.path.as_deref()
			.and_then(|path| std::path::Path::new(path).file_stem())
			.and_then(|name| name.to_str()).unwrap_or("altyazi");
		#[cfg(target_os = "android")]
		{
			let Some(h) = self.handle else {
				self.note = "kayıt: açık dosya yok".into();
				return;
			};
			self.saf_yaz(h, &varsayilan.to_owned(), format, _export_only);
		}
		#[cfg(windows)]
		{
			let name = format!("{varsayilan}.{format}");
			let filter = if format == "srt" { "SubRip (*.srt)\0*.srt" } else { "Advanced SubStation Alpha (*.ass)\0*.ass" };
			let directory = self.path.as_deref().and_then(|path| std::path::Path::new(path).parent());
			match crate::windows::file_dialog("Altyazıyı kaydet", filter, Some((&name, format)), directory) {
				Ok(Some(path)) => { self.save_to(&path); }
				Ok(None) => (),
				Err(error) => self.note = error,
			}
		}
		#[cfg(not(any(windows, target_os = "android")))]
		{
			let dizin = std::env::var("VELNOSUB_EXTDIR").unwrap_or_else(|_| ".".into());
			self.kayit_hedefi = Some(std::path::Path::new(&dizin)
				.join(format!("{varsayilan}-duzenlenen.{format}")).display().to_string());
		}
	}

	#[cfg(target_os = "android")]
	fn saf_yaz(&mut self, h: c_int, name: &str, format: &str, export_only: bool) {
		self.saf_stage(name, format, export_only, None, |_, cpath| write_document(h, cpath));
	}

	/// Kopyası `kopya` olan asıl belgenin üzerine yazar; belgeye artık ulaşılamıyorsa
	/// Java tarafı kayıt yerini sorar.
	#[cfg(target_os = "android")]
	fn android_uzerine_yaz(&mut self, kopya: String) {
		let Some(h) = self.handle else { return };
		let ad = std::path::Path::new(&kopya).file_stem().unwrap_or_default().to_string_lossy().into_owned();
		self.saf_stage(&ad, self.belge_bicimi(), false, Some(&kopya), |_, cpath| write_document(h, cpath));
	}

	#[cfg(target_os = "android")]
	fn saf_stage(&mut self, name: &str, format: &str, export_only: bool, uzerine: Option<&str>,
		write: impl FnOnce(&std::path::Path, &CStr) -> Result<(), String>) {
		if self.android_belge.is_some() { return; }

		let dir = std::env::var_os("VELNOSUB_CACHE").map(std::path::PathBuf::from)
			.unwrap_or_else(std::env::temp_dir);
		static STAGE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
		let id = STAGE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
		let folder = dir.join(format!("velnosub-export-{}-{id}", std::process::id()));
		let name = format!("{name}.{format}");
		let path = folder.join(&name);
		let Ok(cpath) = CString::new(path.as_os_str().as_encoded_bytes()) else { return };
		if let Err(error) = std::fs::create_dir(&folder) {
			self.note = format!("Kayıt hazırlığı başarısız: {error}");
			return;
		}
		if let Err(error) = write(&path, &cpath) {
			self.note = format!("kayıt hatası: {error}");
			Self::remove_saf_stage(&path);
			return;
		}
		let (tur, baslik) = uzerine.map_or((3, name.as_str()), |kopya| (4, kopya));
		self.android_belge_sec(AndroidBelge::Kaydet(path.clone(), export_only), tur, &path.to_string_lossy(), baslik);
		if self.android_belge.is_none() {
			Self::remove_saf_stage(&path);
		}
	}

	#[cfg(target_os = "android")]
	fn remove_saf_stage(path: &std::path::Path) {
		let _ = std::fs::remove_file(path);
		if let Some(folder) = path.parent() {
			let _ = std::fs::remove_dir(folder);
		}
	}

	#[cfg(target_os = "android")]
	fn filtreli_disari_aktar(&mut self, script: &CStr, name: &str) {
		let Some(h) = self.handle else {
			self.note = "Dışa aktarmak için altyazı aç".into();
			return;
		};
		let shim = CString::new(include_str!("../../tools/cross/velnosub-aegisub.lua")).unwrap();
		let path = CString::new(self.path.as_deref().unwrap_or("")).unwrap_or_default();
		let Ok(filter) = CString::new(name) else { return };
		let copy = unsafe {
			velnosub_abi_run_script(h, -1, shim.as_ptr(), script.as_ptr(), filter.as_ptr(), path.as_ptr(),
				self.video.as_ref().map_or(-1, |v| v.handle), 1)
		};
		if copy < 0 {
			self.note = format!("Filtre hatası: {}", last_error());
			return;
		}
		self.saf_yaz(copy, "altyazi-filtreli", "ass", true);
		unsafe { velnosub_abi_close(copy) };
	}

	#[cfg(target_os = "android")]
	fn android_belge_sec(&mut self, belge: AndroidBelge, kind: c_int, path: &str, title: &str) {
		if self.android_belge.is_some() {
			return;
		}
		let app = crate::DOCUMENT_ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
		let Some(app) = app.as_ref() else { return };
		let (Ok(path), Ok(title)) = (CString::new(path), CString::new(title)) else { return };
		let rc = unsafe { velnosub_abi_document_pick(
			app.vm_as_ptr(), app.activity_as_ptr(), kind, path.as_ptr(), title.as_ptr(),
		) };
		if rc == 0 {
			if matches!(belge, AndroidBelge::Ac(SecimTur::Video)) {
				self.stop_timeline_playback();
			}
			self.android_belge = Some(belge);
		} else {
			self.note = "Android belge seçicisi açılamadı".into();
		}
	}

	#[cfg(target_os = "android")]
	fn android_belge_sonucu(&mut self, ctx: &egui::Context) {
		if self.android_belge.is_none() {
			return;
		}
		let mut buf = [0u8; 4096];
		let status = unsafe { velnosub_abi_document_poll(buf.as_mut_ptr().cast(), buf.len()) };
		if status == 0 {
			if matches!(self.android_belge, Some(AndroidBelge::Ac(SecimTur::Video))) { return; }
			egui::Modal::new(egui::Id::unique("android_belge")).show(ctx, |ui| {
				ui.spinner();
				ui.label("Dosya işlemi bekleniyor…");
			});
			ctx.request_repaint_after(std::time::Duration::from_millis(120));
			return;
		}
		let belge = self.android_belge.take().unwrap();
		if status != 1 {
			if let AndroidBelge::Kaydet(path, _) = &belge {
				Self::remove_saf_stage(path);
			}
			self.note = if status == 2 {
				"Dosya işlemi iptal edildi".into()
			} else {
				let detail = CStr::from_bytes_until_nul(&buf).unwrap().to_string_lossy();
				if detail.is_empty() { "Dosya okunamadı veya yazılamadı".into() }
				else { format!("Dosya işlemi başarısız: {detail}") }
			};
			if status == 2 && matches!(belge, AndroidBelge::MacroOpen) {
				if let Some(form) = self.macro_form.take() { self.submit_macro_form(form, 1); }
			}
			return;
		}
		let Ok(path) = CStr::from_bytes_until_nul(&buf) else {
			// C tarafı yolu NUL ile bitirmediyse çökme yerine işlemi iptal et.
			if let AndroidBelge::Kaydet(path, _) = &belge {
				Self::remove_saf_stage(path);
			}
			self.note = "dosya yolu okunamadı".into();
			return;
		};
		let path = path.to_string_lossy();
		match belge {
			AndroidBelge::LuaModule => self.import_lua_module(&path),
			AndroidBelge::Ac(tur) => self.secilen_dosya(tur, &path),
			AndroidBelge::MacroOpen => self.finish_macro_open(&path),
			AndroidBelge::MacroSave(mut output) => {
				let next = output.document.take().unwrap();
				self.apply_macro_snapshot(&output.name, next);
			}
			AndroidBelge::Kaydet(staged, true) => {
				Self::remove_saf_stage(&staged);
				self.note = "Dosya dışa aktarıldı".into();
			}
			AndroidBelge::Kaydet(staged, false) => {
				self.path = Some(staged.to_string_lossy().into_owned());
				self.save_path = self.path.clone();
				if let Some(previous) = self.android_saved_snapshot.replace(staged) {
					Self::remove_saf_stage(&previous);
				}
				self.saved_revision = self.current_revision;
				self.son_an = None;
				self.note = "dosya kaydedildi".into();
				self.finish_pending_document();
			}
		}
	}

	fn finish_pending_document(&mut self) {
		match self.bekleyen_belge.take() {
			Some(PendingDocumentAction::Open(path)) => {
				if let Err(error) = self.load(&path) {
					self.note = error;
				}
			}
			Some(PendingDocumentAction::New) => self.new_document(),
			#[cfg(target_os = "android")]
			Some(PendingDocumentAction::Close) => {
				let activity = crate::DOCUMENT_ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
				if let Some(app) = activity.as_ref() {
					let rc = unsafe {
						velnosub_abi_document_pick(app.vm_as_ptr(), app.activity_as_ptr(),
							-1, c"".as_ptr(), c"".as_ptr())
					};
					if rc != 0 {
						self.note = "Android etkinliği kapatılamadı".into();
					}
				}
			}
			#[cfg(windows)]
			Some(PendingDocumentAction::Close) => self.windows_close = true,
			None => (),
		}
	}

	fn belge_pencereleri(&mut self, ctx: &egui::Context) {
		if self.kayit_hedefi.is_none() {
			if let Some(action) = self.bekleyen_belge.clone() {
				let (message, discard) = match action {
					PendingDocumentAction::Open(_) => (
						"Başka bir dosya açmadan önce değişiklikleri kaydetmek ister misin?",
						"Kaydetmeden aç",
					),
					PendingDocumentAction::New => (
						"Yeni altyazı açmadan önce değişiklikleri kaydetmek ister misin?",
						"Kaydetmeden devam et",
					),
					#[cfg(any(windows, target_os = "android"))]
					PendingDocumentAction::Close => (
						"Çıkmadan önce değişiklikleri kaydetmek ister misin?", "Kaydetmeden çık",
					),
				};
				let yanit = egui::Modal::new(egui::Id::unique("kaydedilmemis")).show(ctx, |ui| {
					ui.heading("Kaydedilmemiş değişiklikler");
					ui.label(message);
					ui.horizontal_wrapped(|ui| {
						if ui.button("Kaydet").clicked() {
							self.kaydet();
							if !self.belge_degisti() {
								self.finish_pending_document();
							}
						}
						if ui.button(discard).clicked() {
							self.finish_pending_document();
						}
						if ui.button("İptal").clicked() {
							self.bekleyen_belge = None;
						}
					});
				});
				if yanit.should_close() { self.bekleyen_belge = None; }
			}
		}
		if let Some(mut hedef) = self.kayit_hedefi.take() {
			let mut kapat = false;
			egui::Modal::new(egui::Id::unique("kayit_hedefi")).show(ctx, |ui| {
				ui.heading("Farklı kaydet");
				ui.label("Çıktı dosyasının yolu (.ass veya .srt)");
				ui.text_edit_singleline(&mut hedef);
				ui.label(&self.note);
				if ui.button("Kaydet").clicked() {
					if std::path::Path::new(&hedef).exists() {
						self.note = "Bu dosya zaten var. Yeni bir dosya adı gir.".into();
					} else if self.save_to(&hedef) {
						kapat = true;
						self.finish_pending_document();
					}
				}
				if ui.button("İptal").clicked() { kapat = true; }
			});
			if !kapat { self.kayit_hedefi = Some(hedef); }
		}
	}

	fn save_to(&mut self, path: &str) -> bool {
		self.proje_bilgisi_yaz(path);
		let Some(h) = self.handle else {
			self.note = "kayıt: açık dosya yok".into();
			return false;
		};
		let result = CString::new(path).map_err(|error| error.to_string())
			.and_then(|out_path| self.belgeyi_yaz(h, &out_path));
		self.note = match &result {
			Ok(()) => {
				self.path = Some(path.to_owned());
				self.save_path = Some(path.to_owned());
				self.saved_revision = self.current_revision;
				self.son_an = None;
				format!("kaydedildi: {path}")
			}
			Err(e) => format!("kayıt hatası: {e}"),
		};
		result.is_ok()
	}

	/// P4.3: video kolu aç; bir kare ertelendi (ui'da doku kurulumu).
	fn load_video(&mut self, ctx: &egui::Context, ready: ReadyVideo) -> Result<(), String> {
		let ReadyVideo { mut opened, path: ender, first_frame } = ready;
		let h = opened.0.take().expect("video handle");
		let (w, hgt, fps, kareler) = match video_geom(h) {
			Ok(geom) => geom,
			Err(e) => {
				unsafe { velnosub_abi_video_close(h) };
				return Err(e);
			}
		};
		if kareler <= 0 {
			unsafe { velnosub_abi_video_close(h) };
			return Err("video karesi yok".into());
		}
		let mut zamanlar = vec![0; kareler as usize];
		if unsafe { velnosub_abi_video_timeline(h, zamanlar.as_mut_ptr(), kareler) } < 0 {
			let error = last_error();
			unsafe { velnosub_abi_video_close(h) };
			return Err(error);
		}
		let keys = unsafe { velnosub_abi_video_keyframes(h, std::ptr::null_mut(), 0) };
		let mut ana_kareler = vec![0; keys.max(0) as usize];
		if keys > 0 {
			unsafe { velnosub_abi_video_keyframes(h, ana_kareler.as_mut_ptr(), keys) };
		}
		let mut obuf = vec![0u8; 160];
		let n = unsafe {
			velnosub_abi_video_info(h, obuf.as_mut_ptr() as *mut c_char, obuf.len() as c_int)
		};
		let bilgi = if n < 0 {
			last_error()
		} else {
			unsafe {
				CStr::from_ptr(obuf.as_ptr() as *const c_char)
					.to_string_lossy()
					.into_owned()
			}
		};
		let texture = ctx.load_texture("video-first-frame", first_frame, egui::TextureOptions::default());
		self.stop_timeline_playback();
		if let Some(v) = self.video.take() {
			unsafe { velnosub_abi_video_close(v.handle) };
		}
		let cozucu = match cozucu::Cozucu::yeni(ctx, h, w, hgt, kareler) {
			Ok(cozucu) => cozucu,
			Err(hata) => {
				unsafe { velnosub_abi_video_close(h) };
				return Err(hata);
			}
		};
		self.video = Some(VideoSection {
			handle: h,
			w,
			hgt,
			fps,
			kareler,
			zamanlar,
			ana_kareler,
			external_times: None,
			external_keys: None,
			frame: 0,
			info: bilgi.clone(),
			cozucu,
			istenen: None,
			dok: texture,
			resim: None,
			alt: None,
			olcek_yuzdesi: None,
			preview_ratio: None,
			yol: ender,
			altyazi_akisi: 0,
			oynat: false,
			son_tik: None,
			birim: 0.0,
			satir_bas: 0,
			satir_uzun: 0,
			satir_kipi: None,
			coz_ms: 0,
		});
		self.note = format!("video açıldı: {w}x{hgt}, {kareler} kare");
		if let Some(video) = self.video.as_mut() { video.altyazi_akisi = kapsayici::akislari_oku(&video.yol).len(); }
		self.video_acildi(ctx);
		Ok(())
	}

	fn audio_open(ender: &str, cancel: &std::sync::atomic::AtomicBool) -> Result<OpenedAudio, String> {
		let yol = CString::new(ender).map_err(|e| e.to_string())?;
		let uzanti = std::path::Path::new(ender).extension().and_then(|ext| ext.to_str());
		let h = if uzanti.is_some_and(|ext| ext.eq_ignore_ascii_case("pcm")) {
			unsafe { velnosub_abi_audio_open(yol.as_ptr(), 48000, 2) }
		} else {
			unsafe {
				velnosub_ui_open_audio(
					yol.as_ptr(), audio_cancelled, (cancel as *const std::sync::atomic::AtomicBool).cast(),
				)
			}
		};
		document_io_result(h, "Ses dosyası açılamadı").map(|h| OpenedAudio(Some(h)))
	}

	fn load_audio(&mut self, mut opened: OpenedAudio, path: String) -> Result<(), String> {
		let h = opened.0.take().expect("audio handle");
		let mut obuf = vec![0u8; 160];
		let n = unsafe {
			velnosub_abi_audio_info(h, obuf.as_mut_ptr() as *mut c_char, obuf.len() as c_int)
		};
		let bilgi = if n < 0 {
			last_error()
		} else {
			unsafe {
				CStr::from_ptr(obuf.as_ptr() as *const c_char)
					.to_string_lossy()
					.into_owned()
			}
		};
		let toplam = unsafe { velnosub_abi_audio_len64(h) };
		if toplam <= 0 {
			unsafe { velnosub_abi_audio_close(h) };
			return Err("ses verisi yok".into());
		}
		// Task 6: süre hesabı gerçek örnekleme hızıyla yapılır. ABI künyesi
		// "s16 48000Hz 2k ..." biçiminde; çözülemezse 48000/2 varsayılanı.
		let (rate, ch) = crate::audio_timing::ses_kunye_coz(&bilgi);
		if let Some(a) = self.audio.take() {
			unsafe { velnosub_abi_audio_close(a.handle) };
		}
		self.audio = Some(AudioSection {
			handle: h,
			path,
			rate,
			ch,
			toplam,
			info: bilgi,
			ses_durum: "—".into(),
			oynatma_denendi: false,
			konum: 0,
			d0: 0,
			adet: toplam,
			imlec: 0,
			secim: None,
			mod_: if ayarlar::acik("Audio/Spectrum") { SesMod::Spektrum } else { SesMod::Dalga },
			takip: true,
			spek: None,
			spek_anahtar: None,
			spek_doku: None,
			spek_hata: None,
			surukleme: None,
			tut_bas: None,
			tut_son: None,
			zaman: Default::default(),
			gosterge: ses::Gosterge::yeni(),
		});
		self.note = format!("ses açıldı: {toplam} örnek · {rate} Hz · {ch} kanal");
		if let Some(yol) = self.audio.as_ref().map(|ses| ses.path.clone()) { self.son_kullanilana_ekle("ses", &yol); }
		Ok(())
	}
}

impl GridApp {
	// ---- şerit gövdeleri: masaüstü panel ve mobil sekme AYNI gövdeyi paylaşır;
	// `mobil` bayrağı yalnız dokunma hedefi boyunu ve satır düzenini değiştirir ----

	/// Belgenin libass önizlemesini açık ve güncel tutar; hazırsa nesil numarasını
	/// döndürür. `hemen` değilse yazarken yenileme kısa bir duraklamayı bekler.
	fn oniz_hazirla(&mut self, ctx: &egui::Context, h: c_int, gen: usize, yuk: usize, hemen: bool) -> Option<u64> {
		if self.oniz.h != h || self.oniz.gen != gen || self.oniz.yuk != yuk {
			self.oniz = Oniz { h, gen, yuk, ..Oniz::default() };
		} else if let Some(an) = self.oniz.eskidi {
			let kalan = std::time::Duration::from_millis(120).saturating_sub(an.elapsed());
			if hemen || kalan.is_zero() {
				self.oniz = Oniz { h, gen, yuk, ..Oniz::default() };
			} else {
				ctx.request_repaint_after(kalan);
			}
		}
		if !self.oniz.denendi {
			static NESIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
			self.oniz.denendi = true;
			self.oniz.nesil = NESIL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
			let yol = std::env::var("VELNOSUB_FONT").unwrap_or_else(|_| "./DejaVuSans.ttf".into());
			// Açık önizleme varsa çekirdek onu kendisi kapatır.
			self.oniz.hata = match CString::new(yol) {
				Ok(yol) if unsafe { velnosub_abi_render_open(h, gen as c_int, yuk as c_int, yol.as_ptr(), c"Default".as_ptr()) } == 0 => None,
				Ok(_) => Some(format!("önizleme açılamadı: {}", last_error())),
				Err(hata) => Some(format!("font yolu kodlanamadı: {hata}")),
			};
			self.oniz.acik = self.oniz.hata.is_none();
		}
		self.oniz.acik.then_some(self.oniz.nesil)
	}

	/// Çekirdekten ASS PlayRes boyutunu oku (Task 7 ABI).
	fn script_size(&self) -> Option<(i32, i32)> {
		let h = self.handle?;
		let mut w = 0;
		let mut yuk = 0;
		let rc = unsafe { velnosub_abi_script_size(h, &mut w, &mut yuk) };
		if rc == 0 && w > 0 && yuk > 0 {
			Some((w, yuk))
		} else {
			None
		}
	}

	fn open_resample_dialog(&mut self) {
		let Some(source) = self.script_size() else { return };
		let (width, height) = self.video.as_ref().map(|video| (video.w as i32, video.hgt as i32))
			.unwrap_or(source);
		self.resample_dialog = Some(ResampleDialog {
			revision: self.current_revision, source, width, height, aspect_mode: 0,
		});
	}

	fn resample_window(&mut self, ctx: &egui::Context) {
		let Some(mut state) = self.resample_dialog.take() else { return };
		if state.revision != self.current_revision { return; }
		let mut open = true;
		let mut apply = false;
		pencereler::pencere(ctx, "ASS çözünürlüğünü uyarla", &mut open).show(ctx, |ui| {
			ui.label(format!("Kaynak {} × {}", state.source.0, state.source.1));
			ui.horizontal_wrapped(|ui| {
				ui.label("Hedef genişlik");
				ui.add(egui::DragValue::new(&mut state.width).range(1..=16384));
				ui.label("Hedef yükseklik");
				ui.add(egui::DragValue::new(&mut state.height).range(1..=16384));
			});
			ui.radio_value(&mut state.aspect_mode, 0, "Hedef en-boy oranına esnet");
			ui.radio_value(&mut state.aspect_mode, 1, "Kenarlık ekle");
			ui.radio_value(&mut state.aspect_mode, 2, "Kenarlığı çıkar");
			apply = ui.add_enabled(state.source != (state.width, state.height), egui::Button::new("Uygula")).clicked();
		});
		if apply && self.apply_document_edit("ASS çözünürlüğü uyarlandı", |draft| {
			if unsafe { velnosub_abi_resample(draft, state.width, state.height, state.aspect_mode) } == 0 {
				Ok(())
			} else {
				Err(last_error())
			}
		}) {
			return;
		}
		if open {
			self.resample_dialog = Some(state);
		}
	}

	/// Video panelinin üstündeki typeset girişi/araç çubuğu.
	fn typeset_arac_cubugu(&mut self, ui: &mut egui::Ui, mobil: bool) {
		if self.video.is_none() || self.secili.is_none() {
			self.typeset = None;
			return;
		}
		if let Some(t) = &self.typeset {
			if Some(t.satir) != self.secili {
				let (arac, kip) = (t.arac, t.vektor_kip);
				self.typeset = None;
				if !mobil {
					// Aegisub: satır değişince araç açık kalır, yeni satırda sürer.
					self.gorsel_arac(arac);
					if let Some(t) = self.typeset.as_mut() { t.vektor_kip = kip; }
				}
			}
		}
		let aktif = self.typeset.is_some();
		let arac = self.typeset.as_ref().map(|t| t.arac);
		let sec = self.secili.unwrap();
		let mut ters_degis = false;
		let mut move_cevir = false;
		// Masaüstünde araçlar videonun solunda; burada yalnız aracın seçenekleri durur.
		if !mobil && !matches!(arac, Some(Arac::Clip | Arac::Vektor | Arac::Perspektif)) { return; }
		ui.horizontal_wrapped(|su| {
			if !aktif {
				let b = su
					.add(egui::Button::new(format!("{} Typeset", ikon::TUNE)))
					.on_hover_text(
						"seçili satırı video üzerinde taşı, ölçekle, döndür, clip/vektör/XY düzenle",
					);
				if b.clicked() {
					self.typeset_basla(sec);
				}
			} else {
				if mobil { su.label(RichText::new(format!("typeset · satır {}", sec + 1)).weak()); }
				for (a, ad) in [
					(Arac::Tasi, "Taşı"),
					(Arac::Olcek, "Ölçek"),
					(Arac::ZDondur, "Z Döndür"),
					(Arac::Clip, "Clip"),
					(Arac::Vektor, "Vektör"),
					(Arac::XY, "XY"),
					(Arac::Perspektif, "Perspektif"),
				].into_iter().filter(|_| mobil) {
					if su.selectable_label(arac == Some(a), ad).clicked() {
						if let Some(t) = self.typeset.as_mut() {
							t.arac_sec(a);
						}
					}
				}
				if arac == Some(Arac::Tasi) && su.button("\\pos ↔ \\move")
					.on_hover_text("Sabit konumu harekete, hareketi sabit konuma çevir").clicked() { move_cevir = true; }
				if matches!(arac, Some(Arac::Clip | Arac::Vektor)) {
					let ic = self
						.typeset
						.as_ref()
						.map(|t| t.iclip)
						.unwrap_or(false);
					if su.selectable_label(ic, "ters (iclip)").clicked() {
						ters_degis = true;
					}
				}
				if arac == Some(Arac::Perspektif) {
					if let Some(hata) = perspektif::kip_cubugu(su) { self.note = hata; }
				}
				if arac == Some(Arac::Vektor) {
					if let Some(t) = self.typeset.as_mut() {
						let adi = gorsel::VEKTOR_KIPLERI.iter().find(|kip| kip.0 == t.vektor_kip).map_or("", |kip| kip.1);
						let onceki = t.vektor_kip;
						egui::ComboBox::from_id_salt("vektor-kip").selected_text(adi).show_ui(su, |ui| {
							for (kip, ad, aciklama) in gorsel::VEKTOR_KIPLERI {
								ui.selectable_value(&mut t.vektor_kip, kip, ad).on_hover_text(aciklama);
							}
						});
						if t.vektor_kip != onceki { t.arac_sec(Arac::Vektor); }
					}
				}
				if mobil && su.button(format!("{} kapat", ikon::CLOSE)).clicked() {
					self.typeset = None;
				}
			}
		});
		if move_cevir { self.secilide_move_cevir(); }
		if ters_degis {
			self.typeset_iclip_degistir(sec);
		}
		ui.add_space(2.0);
	}

	/// Seçili satırı typeset kipine al; satır görünmüyorsa başına atla.
	fn typeset_basla(&mut self, idx: usize) {
		if self.handle.is_none() {
			self.note = "typeset: açık dosya yok".into();
			return;
		}
		let Some(metin) = self.rows.get(idx).map(|r| r.text.clone()) else {
			self.note = "typeset: satır bulunamadı".into();
			return;
		};
		let (sw, sh) = self
			.script_size()
			.or_else(|| {
				self.video
					.as_ref()
					.map(|v| (v.w as i32, v.hgt as i32))
			})
			.unwrap_or((384, 288));
		let bas = self
			.rows
			.get(idx)
			.and_then(|r| ass_ms(&r.bas).ok());
		let son = self
			.rows
			.get(idx)
			.and_then(|r| ass_ms(&r.son).ok());
		if let Some(v) = self.video.as_mut() {
			v.oynat = false;
			v.son_tik = None;
			if v.kareler > 0 && v.fps > 0.0 {
				if let (Some(b), Some(s)) = (bas, son) {
					let ms = i64::from(v.kare_zamani(v.frame));
					if ms < b || ms > s || s <= b {
						let k = v.zamanlar.partition_point(|&start| i64::from(start) < b).min(v.zamanlar.len() - 1) as i32;
						v.frame = k;
					}
				}
			}
		}
		self.typeset = Some(Typeset::yeni(idx, metin, sw, sh));
		if let Some(a) = self.audio.as_ref() {
			unsafe {
				velnosub_abi_audio_stop(a.handle);
			}
		}
		self.note = format!("typeset: satır {} hazır", idx + 1);
	}

	/// Seçili satırın stil hizası (1..9); geçersizse alt-orta.
	fn satir_hiza(&self, idx: usize) -> i32 {
		let Some(r) = self.rows.get(idx) else {
			return 2;
		};
		self.stiller
			.iter()
			.find(|s| s.name.trim() == r.stil.trim())
			.map(|s| s.alignment)
			.filter(|h| (1..=9).contains(h))
			.unwrap_or(2)
	}

	/// Satır stilinin dönüş açısı; `scale` alanı "x,y,boşluk,açı" sırasındadır.
	fn satir_acisi(&self, idx: usize) -> f64 {
		self.rows.get(idx)
			.and_then(|r| self.stiller.iter().find(|s| s.name.trim() == r.stil.trim()))
			.and_then(|s| s.scale.split(',').nth(3)?.trim().parse().ok())
			.unwrap_or(0.0)
	}

	/// Stilin etkin ScaleX/ScaleY yüzdesi (satır override'ı yokken taban).
	fn satir_olcek(&self, idx: usize) -> (f64, f64) {
		let Some(r) = self.rows.get(idx) else {
			return (100.0, 100.0);
		};
		let Some(s) = self
			.stiller
			.iter()
			.find(|s| s.name.trim() == r.stil.trim())
		else {
			return (100.0, 100.0);
		};
		let mut it = s.scale.split(',').filter_map(|v| {
			let x = v.trim().parse::<f64>().ok()?;
			(x > 0.0).then_some(x)
		});
		(
			it.next().unwrap_or(100.0),
			it.next().unwrap_or(100.0),
		)
	}

	/// `\clip` ↔ `\iclip` anahtarını mevcut geometriyle değiştir.
	fn typeset_iclip_degistir(&mut self, idx: usize) {
		let Some(t) = self.typeset.as_ref() else {
			return;
		};
		let metin = t.metin.clone();
		let arac = t.arac;
		let yeni_ic = !t.iclip;
		if ass_tags::etiket_al(&metin, "clip").is_none()
			&& ass_tags::etiket_al(&metin, "iclip").is_none()
		{
			self.note = "ters: önce bir clip çiz".into();
			return;
		}
		if arac == Arac::Clip && t.clip.is_none() {
			self.note =
				"ters: mevcut clip vektör; önce Vektör aracını kullan".into();
			return;
		}
		if arac == Arac::Vektor && t.vektor.is_none() {
			self.note = "ters: vektör noktaları okunamadı".into();
			return;
		}
		let previous = if yeni_ic { "clip" } else { "iclip" };
		let Some(raw) = ass_tags::etiket_al(&metin, previous) else { return };
		let yeni = ass_tags::etiket_yaz(&ass_tags::etiket_sil(&metin, previous),
			if yeni_ic { "iclip" } else { "clip" }, &raw);
		if self.typeset_uygula(idx, yeni) {
			if let Some(t) = self.typeset.as_mut() {
				t.iclip = yeni_ic;
			}
		}
	}


	/// Seçili satırı video üzerine çiz; sürüklemede geçici metin/egui
	/// önizlemesi, bırakınca tek `edit_line` commit'i.
	fn typeset_cek(
		&mut self,
		ui: &mut egui::Ui,
		dik: egui::Rect,
		gen: usize,
		yuk: usize,
		ms: i32,
	) {
		let Some(h) = self.handle else {
			self.typeset = None;
			return;
		};
		let Some(sec) = self.secili else {
			self.typeset = None;
			return;
		};
		let Some(t0) = self.typeset.as_ref() else {
			return;
		};
		if t0.satir != sec || gen == 0 || yuk == 0 || !self.oniz.acik {
			return;
		}
		let metin = self
			.rows
			.get(sec)
			.map(|r| r.text.clone())
			.unwrap_or_default();
		let hiza_stil = self.satir_hiza(sec);
		let (stil_fscx, stil_fscy) = self.satir_olcek(sec);
		let n = gen * yuk * 4;
		let mut sag_tik = None;
		let kayitli_duzlem = self.handle.and_then(|h| perspektif::duzlem_oku(h, sec));
		let mut yeni_duzlem = None;
		let commit = {
			let Some(t) = self.typeset.as_mut() else {
				return;
			};
			if t.metin != metin {
				if t.perspective.as_ref().is_some_and(|edit| edit.text != metin) {
					t.perspective = None;
				}
				t.gecici = None;
				t.surukleme = None;
				t.clip_surukle = None;
				t.vektor_surukle = None;
				t.xy_surukle = None;
				t.clip_hazir = false;
				t.vektor_hazir = false;
				t.xy_hazir = false;
			}
			t.metin = metin.clone();
			let render_metin = t
				.gecici
				.clone()
				.unwrap_or_else(|| metin.clone());
			if t.tampon.len() != n {
				t.tampon = vec![0u8; n];
				t.son_satir = usize::MAX;
				t.son_ms = i32::MIN;
				t.son_metin.clear();
				t.dok = None;
				t.bbox = None;
			}
			if t.son_satir != sec
				|| t.son_ms != ms
				|| t.son_metin != render_metin
				|| t.dok.is_none()
			{
				match satir_metin_cek(
					h,
					sec,
					&render_metin,
					ms,
					&mut t.tampon,
				) {
					Err(e) => {
						t.hata = Some(e);
						t.dok = None;
						t.bbox = None;
					}
					Ok(_) => {
						let img = egui::ColorImage::from_rgba_unmultiplied(
							[gen, yuk],
							&t.tampon,
						);
						let ad =
							format!("vtypeset_{}_{}_{}", h, sec, ms);
						t.dok = Some(ui.ctx().load_texture(
							ad,
							img,
							egui::TextureOptions::LINEAR,
						));
						t.bbox = alfa_bbox(&t.tampon, gen, yuk, 4);
						t.son_satir = sec;
						t.son_ms = ms;
						t.son_metin = render_metin;
						t.hata = None;
					}
				}
			}
			let bbpx = match t.bbox {
				Some(b) => b,
				None => {
					if matches!(
						t.arac,
						Arac::Clip | Arac::Vektor | Arac::XY
					) {
						egui::Rect::from_min_max(
							egui::pos2(0.0, 0.0),
							egui::pos2(gen as f32, yuk as f32),
						)
					} else {
						let hata = t.hata.clone().unwrap_or_else(|| {
							"bu karede satır görünmüyor".into()
						});
						ui.label(
							RichText::new(format!("typeset: {hata}"))
								.weak(),
						);
						return;
					}
				}
			};
			let e = crate::visual_geom::esleme_doldur(
				t.script_w,
				t.script_h,
				crate::visual_geom::Alan {
					x: dik.left(),
					y: dik.top(),
					w: dik.width(),
					h: dik.height(),
				},
			);
			let kx = dik.width() / gen as f32;
			let ky = dik.height() / yuk as f32;
			let bb = egui::Rect::from_min_max(
				dik.min + egui::vec2(bbpx.min.x * kx, bbpx.min.y * ky),
				dik.min + egui::vec2(bbpx.max.x * kx, bbpx.max.y * ky),
			);
			let hiza = ass_tags::etiket_al(&metin, "an")
				.and_then(|v| sayilar_al(&v).first().copied())
				.map(|v| v as i32)
				.filter(|v| (1..=9).contains(v))
				.unwrap_or(hiza_stil);
			let pos_ass = ass_tags::etiket_al(&metin, "pos").and_then(|v| {
				let s = sayilar_al(&v);
				if s.len() >= 2 {
					Some((s[0], s[1]))
				} else {
					None
				}
			});
			let org_ass = ass_tags::etiket_al(&metin, "org").and_then(|v| {
				let s = sayilar_al(&v);
				if s.len() >= 2 {
					Some((s[0], s[1]))
				} else {
					None
				}
			});
			let pivot = if let Some((x, y)) = org_ass.or(pos_ass) {
				let (px, py) = crate::visual_geom::ass_to_ekran(x, y, &e);
				egui::pos2(px, py)
			} else {
				hiza_ankraj(bb, hiza)
			};
			let tutamaclar = [
				bb.left_top(),
				bb.right_top(),
				bb.right_bottom(),
				bb.left_bottom(),
			];
			if t.arac == Arac::Perspektif && t.perspective.is_none() {
				let sayi = |tag: &str| ass_tags::etiket_al(&metin, tag).and_then(|value| sayilar_al(&value).first().copied());
				let rotated = ["frx", "fry", "frz", "fr", "fax", "fay"].into_iter()
					.any(|tag| sayi(tag).is_some_and(|angle| angle.abs() > 0.001));
				let animated = ["move", "t"].into_iter().any(|tag| ass_tags::etiket_al(&metin, tag).is_some());
				if animated {
					t.hata = Some("Perspektif için hareketsiz bir satır seç (\\move ve \\t olmadan)".into());
				} else if rotated {
					// Dönük satır: düz halinin kutusu ölçülür, köşeler etiketlerle izdüşürülür.
					let mut duz = metin.clone();
					for tag in ["frx", "fry", "frz", "fr", "fax", "fay", "org"] { duz = ass_tags::etiket_sil(&duz, tag); }
					let mut tampon = vec![0u8; n];
					let kutu = satir_metin_cek(h, sec, &duz, ms, &mut tampon).ok().and_then(|_| alfa_bbox(&tampon, gen, yuk, 4));
					let kurulan = kutu.and_then(|b| {
						let (ox, oy) = (f64::from(t.script_w) / gen as f64, f64::from(t.script_h) / yuk as f64);
						let bas = (f64::from(b.min.x) * ox, f64::from(b.min.y) * oy);
						let boy = (f64::from(b.width()) * ox, f64::from(b.height()) * oy);
						let olcek = (sayi("fscx").filter(|v| *v > 0.0).unwrap_or(stil_fscx) / 100.0,
							sayi("fscy").filter(|v| *v > 0.0).unwrap_or(stil_fscy) / 100.0);
						let capa = hiza_ankraj(b, hiza);
						let konum = pos_ass.unwrap_or((f64::from(capa.x) * ox, f64::from(capa.y) * oy));
						let anchor = ((konum.0 - bas.0) / boy.0, (konum.1 - bas.1) / boy.1);
						let size = (boy.0 / olcek.0, boy.1 / olcek.1);
						let donusum = crate::perspective::Transform {
							origin: org_ass.unwrap_or(konum), position: konum, scale: olcek,
							rotation: [sayi("frx").unwrap_or(0.0), sayi("fry").unwrap_or(0.0), sayi("frz").or_else(|| sayi("fr")).unwrap_or(0.0)],
							shear: sayi("fax").unwrap_or(0.0),
						};
						Some((crate::perspective::project(&donusum, size, anchor, perspektif::EKRAN_Z)?, size, anchor, olcek, donusum.origin))
					});
					match kurulan {
						Some((quad, size, anchor, olcek, org)) => t.perspective = Some(PerspectiveEdit {
							sekil: crate::perspective::Sekil::yeni(quad, kayitli_duzlem),
							org, size, anchor, olcek, text: metin.clone(), drag: None,
						}),
						None => t.hata = Some("Satırın perspektifi okunamadı".into()),
					}
				} else {
					let quad = tutamaclar.map(|p| crate::visual_geom::ekran_to_ass(p.x, p.y, &e));
					let width = quad[1].0 - quad[0].0;
					let height = quad[3].1 - quad[0].1;
					let alignment = hiza_ankraj(bb, hiza);
					let anchor = pos_ass.unwrap_or_else(|| crate::visual_geom::ekran_to_ass(alignment.x, alignment.y, &e));
					let scale = |tag, fallback| ass_tags::etiket_al(&metin, tag)
						.and_then(|value| sayilar_al(&value).first().copied())
						.filter(|&value| value > 0.0).unwrap_or(fallback);
					let olcek = (scale("fscx", stil_fscx) / 100.0, scale("fscy", stil_fscy) / 100.0);
					t.perspective = Some(PerspectiveEdit {
						sekil: crate::perspective::Sekil::yeni(quad, kayitli_duzlem),
						org: org_ass.unwrap_or(anchor),
						olcek,
						size: (width / olcek.0, height / olcek.1),
						anchor: ((anchor.0 - quad[0].0) / width, (anchor.1 - quad[0].1) / height),
						text: metin.clone(),
						drag: None,
					});
				}
			}
			if let Some(edit) = &mut t.perspective { edit.duzlemi_sigdir(); }
			if t.arac == Arac::Clip && !t.clip_hazir {
				t.clip_hazir = true;
				match clip_dik_oku(&metin) {
					Ok(Some((r, ic))) => {
						t.clip = Some(r);
						t.iclip = ic;
					}
					Ok(None) => {
						t.clip = Some((
							0.0,
							0.0,
							t.script_w as f64,
							t.script_h as f64,
						));
						t.iclip = false;
					}
					Err(()) => {
						t.clip = None;
						t.hata = Some(
							"mevcut clip vektör/bozuk; Vektör aracını kullan"
								.into(),
						);
					}
				}
			}
			if t.arac == Arac::Vektor && !t.vektor_hazir {
				t.vektor_hazir = true;
				if let Some((p, ic)) = clip_vektor_oku(&metin) {
					t.vektor = Some(p);
					t.iclip = ic;
				} else {
					match clip_dik_oku(&metin) {
						Ok(Some((r, ic))) => {
							t.vektor = Some(vec![
								(r.0, r.1),
								(r.2, r.1),
								(r.2, r.3),
								(r.0, r.3),
							]);
							t.iclip = ic;
						}
						Ok(None) if t.vektor_kip != VektorKip::Surukle => {
							t.vektor = Some(Vec::new());
							t.iclip = false;
						}
						Ok(None) => {
							t.vektor = Some(vec![
								(0.0, 0.0),
								(t.script_w as f64, 0.0),
								(t.script_w as f64, t.script_h as f64),
								(0.0, t.script_h as f64),
							]);
							t.iclip = false;
						}
						Err(()) => {
							t.vektor = None;
							t.hata = Some(
								"bozuk clip; vektör noktaları okunamadı"
									.into(),
							);
						}
					}
				}
			}
			if t.arac == Arac::XY && !t.xy_hazir {
				t.xy_hazir = true;
				t.frx = ass_tags::etiket_al(&metin, "frx")
					.and_then(|v| sayilar_al(&v).first().copied())
					.unwrap_or(0.0);
				t.fry = ass_tags::etiket_al(&metin, "fry")
					.and_then(|v| sayilar_al(&v).first().copied())
					.unwrap_or(0.0);
			}
			if t.arac == Arac::Clip && t.clip.is_none() {
				t.hata = Some(
					"mevcut clip vektör/bozuk; Vektör aracını kullan"
						.into(),
				);
			}
			if t.arac == Arac::Vektor && t.vektor.is_none() {
				t.hata =
					Some("bozuk clip; vektör noktaları okunamadı".into());
			}
			let clip_kose = t.clip.map(|r| {
				let k = [
					crate::visual_geom::ass_to_ekran(r.0, r.1, &e),
					crate::visual_geom::ass_to_ekran(r.2, r.1, &e),
					crate::visual_geom::ass_to_ekran(r.2, r.3, &e),
					crate::visual_geom::ass_to_ekran(r.0, r.3, &e),
				];
				k.map(|(x, y)| egui::pos2(x, y))
			});
			let vektor_ekran: Option<Vec<egui::Pos2>> = t.vektor.as_ref().map(|p| {
				p.iter()
					.map(|(x, y)| {
						let (sx, sy) =
							crate::visual_geom::ass_to_ekran(*x, *y, &e);
						egui::pos2(sx, sy)
					})
					.collect()
			});
			let resp = ui.interact(
				dik,
				ui.scope_id().with(("typeset", sec)),
				egui::Sense::click_and_drag(),
			);
			// Vektör aracında sağ tık nokta siler.
			if t.arac != Arac::Vektor { sag_tik = Some(resp.clone()); }
			let p = resp
				.interact_pointer_pos()
				.or_else(|| ui.input(|i| i.pointer.interact_pos()))
				.or_else(|| ui.input(|i| i.pointer.latest_pos()));
			let fscx = ass_tags::etiket_al(&metin, "fscx")
				.and_then(|v| sayilar_al(&v).first().copied())
				.filter(|v| *v > 0.0)
				.unwrap_or(stil_fscx);
			let fscy = ass_tags::etiket_al(&metin, "fscy")
				.and_then(|v| sayilar_al(&v).first().copied())
				.filter(|v| *v > 0.0)
				.unwrap_or(stil_fscy);
			let frz = ass_tags::etiket_al(&metin, "frz")
				.and_then(|v| sayilar_al(&v).first().copied())
				.unwrap_or(0.0);
			if resp.drag_started() {
				// Sürükleme birkaç piksel sonra algılanır; tutulan yer basılan noktadır.
				if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(p) {
					let mut basla = false;
					match t.arac {
						Arac::Tasi => {
							t.tasi_uc = gorsel::tasi_uclari(&metin).into_iter().find(|(_, uc)| {
								let uc = crate::visual_geom::ass_to_ekran(uc.0, uc.1, &e);
								crate::visual_geom::tutamac((p.x, p.y), uc, 14.0)
							}).map(|(uc, _)| uc);
							if t.tasi_uc.is_none() && bb.expand(8.0).contains(p) {
								basla = true;
							}
						}
						Arac::Olcek => {
							t.olcek_eksen = None;
							for (yatay, c) in olcek_kenarlari(bb, pivot) {
								if crate::visual_geom::tutamac((p.x, p.y), (c.x, c.y), 14.0) {
									basla = true;
									t.olcek_eksen = Some(yatay);
									break;
								}
							}
							for c in tutamaclar {
								if basla { break; }
								if crate::visual_geom::tutamac(
									(p.x, p.y),
									(c.x, c.y),
									24.0,
								) {
									basla = true;
									break;
								}
							}
						}
						Arac::ZDondur => {
							let c = dondur_tutamac(bb, t.oniz_aci);
							if crate::visual_geom::tutamac(
								(p.x, p.y),
								(c.x, c.y),
								24.0,
							) {
								basla = true;
							}
						}
						Arac::Clip => {
							if let Some(kose) = clip_kose {
								for (i, c) in kose.iter().enumerate() {
									if crate::visual_geom::tutamac(
										(p.x, p.y),
										(c.x, c.y),
										24.0,
									) {
										t.clip_surukle = Some(i);
										break;
									}
								}
							}
						}
						Arac::Vektor if t.vektor_kip != VektorKip::Surukle => {
							t.serbest.clear();
							if matches!(t.vektor_kip, VektorKip::Serbest | VektorKip::SerbestYumusak) {
								t.serbest.push(crate::visual_geom::ekran_to_ass(p.x, p.y, &e));
							}
						}
						Arac::Vektor => {
							if let Some(noktalar) = &vektor_ekran {
								for (i, c) in noktalar.iter().enumerate() {
									if crate::visual_geom::tutamac(
										(p.x, p.y),
										(c.x, c.y),
										20.0,
									) {
										t.vektor_surukle = Some(i);
										break;
									}
								}
							}
						}
						Arac::Perspektif => {
							if let Some(edit) = &mut t.perspective { edit.basla(p, &e); }
						}
						Arac::XY => {
							if bb.expand(8.0).contains(p) {
								t.xy_surukle =
									Some((p, t.frx, t.fry));
							}
						}
					}
					if basla {
						let bas_pos = pos_ass.unwrap_or_else(|| {
							let a = hiza_ankraj(bb, hiza);
							crate::visual_geom::ekran_to_ass(a.x, a.y, &e)
						});
						t.oniz_ofs = egui::Vec2::ZERO;
						t.oniz_olcek = 1.0;
						t.oniz_aci = 0.0;
						t.gecici = None;
						t.surukleme = Some(Surukleme {
							bas_pointer: p,
							pivot,
							bas_pos_ass: bas_pos,
							bas_fscx: fscx,
							bas_fscy: fscy,
							bas_frz: frz,
							bas_metin: metin.clone(),
						});
					}
				}
			}
			let tuslar = ui.input(|girdi| girdi.modifiers);
			// Taşırken Shift tek eksene kilitler (Aegisub).
			let kilitli = |p: egui::Pos2, bas: egui::Pos2| if tuslar.shift { bas + gorsel::tek_eksen(p - bas) } else { p };
			if resp.dragged() {
				if let Some(mut p) = p {
					if let Some(s) = t.surukleme.as_ref().filter(|_| t.arac == Arac::Tasi) { p = kilitli(p, s.bas_pointer); }
					if let Some(s) = t.surukleme.as_ref() {
						match t.arac {
							Arac::Tasi => {
								t.oniz_ofs = p - s.bas_pointer;
							}
							Arac::Olcek if t.olcek_eksen.is_some() => {
								let yatay = t.olcek_eksen == Some(true);
								let (bas, simdi) = (s.bas_pointer - s.pivot, p - s.pivot);
								let (bas, simdi) = if yatay { (bas.x, simdi.x) } else { (bas.y, simdi.y) };
								// Oran tutamacın değil, kutu kenarının çapaya uzaklığıyla hesaplanır.
								let pay = KENAR_PAYI * bas.signum();
								let (bas, simdi) = (bas - pay, simdi - pay);
								if bas.abs() > 4.0 {
									let (ad, ilk) = if yatay { ("fscx", s.bas_fscx) } else { ("fscy", s.bas_fscy) };
									let oran = f64::from((simdi / bas).clamp(0.05, 20.0));
									t.gecici = Some(if tuslar.alt {
										gorsel::olcek_yaz(&s.bas_metin, [Some(s.bas_fscx * oran), Some(s.bas_fscy * oran)], tuslar.command)
									} else {
										let yeni = Some(ilk * oran);
										gorsel::olcek_yaz(&s.bas_metin, if ad == "fscx" { [yeni, None] } else { [None, yeni] }, tuslar.command)
									});
								}
							}
							Arac::Olcek => {
								let d0 = (s.bas_pointer - s.pivot).length();
								if d0 > 4.0 {
									let d = (p - s.pivot).length();
									let oran = (d / d0).clamp(0.05, 20.0);
									let yeni =
										(s.bas_fscx * oran as f64).max(10.0);
									if tuslar.shift || tuslar.command {
										// Shift yalnız baskın ekseni, Ctrl %25 adımlarla ölçekler.
										let yon = p - s.bas_pointer;
										let yatay = yon.x.abs() >= yon.y.abs();
										let eksen = |bu: bool, ilk: f64| (!tuslar.shift || bu).then_some(ilk * f64::from(oran));
										t.oniz_olcek = 1.0;
										t.gecici = Some(gorsel::olcek_yaz(&s.bas_metin, [eksen(yatay, s.bas_fscx), eksen(!yatay, s.bas_fscy)], tuslar.command));
									} else {
										t.gecici = None;
										t.oniz_olcek = (yeni / s.bas_fscx.max(1.0)) as f32;
									}
								}
							}
							Arac::ZDondur => {
								let v0 = s.bas_pointer - s.pivot;
								let v1 = p - s.pivot;
								let mut d =
									v1.y.atan2(v1.x) - v0.y.atan2(v0.x);
								while d > std::f32::consts::PI {
									d -= std::f32::consts::TAU;
								}
								while d < -std::f32::consts::PI {
									d += std::f32::consts::TAU;
								}
								t.oniz_aci = if tuslar.command {
									(gorsel::adima_otur(s.bas_frz + f64::from(d.to_degrees()), 30.0) - s.bas_frz).to_radians() as f32
								} else { d };
							}
							_ => {}
						}
					}
					match t.arac {
						Arac::Tasi => if let Some(uc) = t.tasi_uc {
							t.gecici = Some(gorsel::uc_tasi(&metin, uc, crate::visual_geom::ekran_to_ass(p.x, p.y, &e)));
						},
						Arac::Vektor if matches!(t.vektor_kip, VektorKip::Serbest | VektorKip::SerbestYumusak) => {
							t.serbest.push(crate::visual_geom::ekran_to_ass(p.x, p.y, &e));
						}
						Arac::Clip => {
							if let (Some(i), Some(mut r)) =
								(t.clip_surukle, t.clip)
							{
								let (ax, ay) =
									crate::visual_geom::ekran_to_ass(
										p.x, p.y, &e,
									);
								match i {
									0 => {
										r.0 = ax;
										r.1 = ay;
									}
									1 => {
										r.2 = ax;
										r.1 = ay;
									}
									2 => {
										r.2 = ax;
										r.3 = ay;
									}
									_ => {
										r.0 = ax;
										r.3 = ay;
									}
								}
								let x1 = r.0.min(r.2);
								let y1 = r.1.min(r.3);
								let x2 = r.0.max(r.2);
								let y2 = r.1.max(r.3);
								let r = (x1, y1, x2, y2);
								t.clip = Some(r);
								t.gecici =
									Some(clip_dik_yaz(&metin, r, t.iclip));
							}
						}
						Arac::Vektor => {
							if let (Some(i), Some(mut pts)) =
								(t.vektor_surukle, t.vektor.clone())
							{
								if i < pts.len() {
									let (ax, ay) =
										crate::visual_geom::ekran_to_ass(
											p.x, p.y, &e,
										);
									pts[i] = (
										ax.clamp(0.0, t.script_w as f64),
										ay.clamp(0.0, t.script_h as f64),
									);
									t.vektor = Some(pts.clone());
									t.gecici = Some(clip_vektor_yaz(
										&metin,
										&pts,
										t.iclip,
									));
								}
							}
						}
						Arac::Perspektif => {
							if let Some(edit) = &mut t.perspective {
								let hedef = crate::visual_geom::ekran_to_ass(p.x, p.y, &e);
								if let Some(yeni) = edit.surukle(hedef, ui.input(|i| i.modifiers), &metin) { t.gecici = yeni; }
							}
						}
						Arac::XY => {
							if let Some((bas, fx, fy)) = t.xy_surukle {
								let p = kilitli(p, bas);
								let otur = |aci: f64| aci_derece(if tuslar.command { gorsel::adima_otur(aci, 30.0) } else { aci });
								t.fry = otur(fy + f64::from(p.x - bas.x) * 0.5);
								t.frx = otur(fx - f64::from(p.y - bas.y) * 0.5);
								t.gecici = Some(xy_yaz(
									&metin, t.frx, t.fry,
								));
							}
						}
						_ => {}
					}
				}
			}
			let mut out = None;
			if resp.drag_stopped() {
				if t.tasi_uc.take().is_some() { out = t.gecici.take(); }
				if t.arac == Arac::Vektor && !t.serbest.is_empty() {
					let pay = 1.5 / f64::from(e.olcek.max(1e-3));
					let dugumler = crate::yol::serbest(&t.serbest, pay, t.vektor_kip == VektorKip::SerbestYumusak);
					t.serbest.clear();
					if !dugumler.is_empty() { out = Some(gorsel::yol_yaz(&metin, &dugumler, t.iclip)); }
				}
				if let Some(s) = t.surukleme.take() {
					let p = kilitli(p.unwrap_or(s.bas_pointer), s.bas_pointer);
					let yeni = match t.arac {
						Arac::Tasi => {
							let kx = if e.olcek_x > 1e-6 {
								e.olcek_x as f64
							} else {
								1.0
							};
							let ky = if e.olcek_y > 1e-6 {
								e.olcek_y as f64
							} else {
								1.0
							};
							let dx = (p.x - s.bas_pointer.x) as f64 / kx;
							let dy = (p.y - s.bas_pointer.y) as f64 / ky;
							Some(gorsel::konum_kaydir(&s.bas_metin, (dx, dy), s.bas_pos_ass, false))
						}
						Arac::Olcek if t.olcek_eksen.take().is_some() => t.gecici.take(),
						Arac::Olcek if t.gecici.is_some() => t.gecici.take(),
						Arac::Olcek => {
							let oran = t.oniz_olcek as f64;
							let fx = (s.bas_fscx * oran).max(10.0);
							let fy = (s.bas_fscy * oran).max(10.0);
							let m = ass_tags::etiket_yaz(
								&s.bas_metin,
								"fscx",
								&format!("{fx:.1}"),
							);
							Some(ass_tags::etiket_yaz(
								&m,
								"fscy",
								&format!("{fy:.1}"),
							))
						}
						Arac::ZDondur => {
							let d = t.oniz_aci.to_degrees() as f64;
							let a = aci_derece(s.bas_frz + d);
							Some(ass_tags::etiket_yaz(
								&s.bas_metin,
								"frz",
								&format!("{a:.1}"),
							))
						}
						_ => None,
					};
					if yeni.is_some() {
						out = yeni;
					}
					t.oniz_ofs = egui::Vec2::ZERO;
					t.oniz_olcek = 1.0;
					t.oniz_aci = 0.0;
				}
				if t.clip_surukle.take().is_some() {
					if let Some(y) = t.gecici.clone() {
						out = Some(y);
					}
				}
				if t.vektor_surukle.take().is_some() {
					if let Some(y) = t.gecici.clone() {
						out = Some(y);
					}
				}
				if let Some(edit) = &mut t.perspective {
					if edit.drag.take().is_some() {
						yeni_duzlem = edit.duzlem();
						if let Some(text) = t.gecici.take() {
							edit.text = text.clone();
							out = Some(text);
						}
					}
				}
				if t.xy_surukle.take().is_some() {
					if let Some(y) = t.gecici.clone() {
						out = Some(y);
					}
				}
			}
			if let (Arac::Perspektif, true, Some(edit), Some(p)) = (t.arac, resp.double_clicked(), &mut t.perspective, p) {
				if let Some(text) = edit.cift_tik(crate::visual_geom::ekran_to_ass(p.x, p.y, &e), &metin) {
					yeni_duzlem = edit.duzlem();
					edit.text = text.clone();
					out = Some(text);
				}
			}
			if t.arac == Arac::Vektor && t.vektor_kip != VektorKip::Surukle && resp.clicked() {
				if let Some(p) = p {
					let yakin = 14.0 / f64::from(e.olcek.max(1e-3));
					match gorsel::vektor_tikla(&metin, t.vektor_kip, crate::visual_geom::ekran_to_ass(p.x, p.y, &e), yakin, t.iclip) {
						Ok(yeni) => out = yeni,
						Err(hata) => t.hata = Some(hata),
					}
				}
			}
			// Vektör: kenara tıkla → nokta ekle; uzun bas/sağ tık → nokta sil.
			if t.arac == Arac::Vektor && t.vektor_kip == VektorKip::Surukle && !ass_tags::complex_clip(&metin, if t.iclip { "iclip" } else { "clip" }) {
				if let Some(p) = p {
					if let Some(ekran) = t.vektor.as_ref().map(|pts| {
						pts.iter()
							.map(|(x, y)| {
								let (sx, sy) =
									crate::visual_geom::ass_to_ekran(*x, *y, &e);
								egui::pos2(sx, sy)
							})
							.collect::<Vec<_>>()
					}) {
						let yakin = ekran.iter().position(|c| {
							crate::visual_geom::tutamac(
								(p.x, p.y),
								(c.x, c.y),
								20.0,
							)
						});
						if resp.long_touched() || resp.secondary_clicked() {
							if let Some(i) = yakin {
								if let Some(mut pts) = t.vektor.clone() {
									if pts.len() > 3 {
										pts.remove(i);
										t.vektor_surukle = None;
										t.vektor = Some(pts.clone());
										out = Some(clip_vektor_yaz(
											&metin,
											&pts,
											t.iclip,
										));
									}
								}
							}
						} else if resp.clicked() && yakin.is_none()
							&& ekran.len() >= 2 {
								let mut en = (0usize, f32::MAX);
								for i in 0..ekran.len() {
									let d = kenar_mesafe(
										p,
										ekran[i],
										ekran[(i + 1) % ekran.len()],
									);
									if d < en.1 {
										en = (i, d);
									}
								}
								if en.1 <= 14.0 {
									if let Some(mut pts) = t.vektor.clone() {
										let (ax, ay) =
											crate::visual_geom::ekran_to_ass(
												p.x, p.y, &e,
											);
										pts.insert(
											en.0 + 1,
											(
												ax.clamp(
													0.0,
													t.script_w as f64,
												),
												ay.clamp(
													0.0,
													t.script_h as f64,
												),
											),
										);
										t.vektor = Some(pts.clone());
										out = Some(clip_vektor_yaz(
											&metin,
											&pts,
											t.iclip,
										));
									}
								}
							}
					}
				}
			}
			// Önizleme dokusu ve tutamaçlar.
			let ofs = t.oniz_ofs;
			let olcek = t.oniz_olcek;
			let aci = t.oniz_aci;
			let pv = |p: egui::Pos2| ts_donusum(p, pivot, olcek, aci, ofs);
			let ciz = ui.painter().with_clip_rect(dik);
			if let Some(d) = &t.dok {
				let mut mesh = egui::Mesh::with_texture(d.id());
				let kose = [
					dik.left_top(),
					dik.right_top(),
					dik.right_bottom(),
					dik.left_bottom(),
				];
				let uv = [
					egui::pos2(0.0, 0.0),
					egui::pos2(1.0, 0.0),
					egui::pos2(1.0, 1.0),
					egui::pos2(0.0, 1.0),
				];
				let taban = mesh.vertices.len() as u32;
				for (p, uv) in kose.into_iter().zip(uv) {
					mesh.vertices.push(egui::epaint::Vertex {
						pos: pv(p),
						uv,
						color: egui::Color32::WHITE,
					});
				}
				mesh.add_triangle(taban, taban + 1, taban + 2);
				mesh.add_triangle(taban, taban + 2, taban + 3);
				ciz.add(egui::Shape::mesh(mesh));
			}
			let sari = egui::Color32::from_rgb(255, 210, 70);
			match t.arac {
				Arac::Tasi | Arac::Olcek | Arac::ZDondur => {
					let kose: Vec<egui::Pos2> = [
						bb.left_top(),
						bb.right_top(),
						bb.right_bottom(),
						bb.left_bottom(),
					]
					.into_iter()
					.map(pv)
					.collect();
					for i in 0..4 {
						ciz.line_segment(
							[kose[i], kose[(i + 1) % 4]],
							egui::Stroke::new(1.5, sari),
						);
					}
					match t.arac {
						Arac::Tasi => {
							ciz.circle_filled(pivot + ofs, 3.0, sari);
							let uclar = gorsel::tasi_uclari(t.gecici.as_deref().unwrap_or(&metin));
							let ekran = |p: (f64, f64)| {
								let (x, y) = crate::visual_geom::ass_to_ekran(p.0, p.1, &e);
								egui::pos2(x, y)
							};
							if let [(TasiUc::Bas, bas), (TasiUc::Son, son), ..] = uclar[..] {
								let (bas, son) = (ekran(bas) + ofs, ekran(son) + ofs);
								let cizgi = egui::Stroke::new(1.5, sari);
								ciz.line_segment([bas, son], cizgi);
								let yon = (son - bas).normalized();
								if yon != egui::Vec2::ZERO {
									let uc = son - yon * 7.0;
									for yan in [yon.rot90(), -yon.rot90()] { ciz.line_segment([uc, uc - yon * 9.0 + yan * 5.0], cizgi); }
								}
							}
							for (uc, nokta) in uclar {
								let merkez = uc == TasiUc::Merkez;
								let nokta = ekran(nokta) + if merkez { egui::Vec2::ZERO } else { ofs };
								let renk = if merkez { egui::Color32::from_rgb(110, 190, 255) } else { sari };
								ciz.circle(nokta, 6.0, renk, egui::Stroke::new(1.0, egui::Color32::BLACK));
							}
						}
						Arac::Olcek => {
							for (_, c) in olcek_kenarlari(bb, pivot) {
								ciz.rect_filled(egui::Rect::from_center_size(pv(c), egui::vec2(9.0, 9.0)), 1.0, sari);
							}
							for c in &kose {
								ciz.circle_filled(*c, 6.0, sari);
								ciz.circle_stroke(
									*c,
									6.0,
									egui::Stroke::new(
										1.0,
										egui::Color32::BLACK,
									),
								);
							}
						}
						_ => {
							let tc = pv(egui::pos2(
								bb.center().x,
								bb.top(),
							));
							let up = egui::vec2(0.0, -30.0);
							let (s, c) = aci.sin_cos();
							let u = egui::vec2(
								up.x * c - up.y * s,
								up.x * s + up.y * c,
							) * olcek;
							let hnd = tc + u;
							ciz.line_segment(
								[tc, hnd],
								egui::Stroke::new(1.5, sari),
							);
							ciz.circle_filled(hnd, 6.0, sari);
							ciz.circle_stroke(
								hnd,
								6.0,
								egui::Stroke::new(
									1.0,
									egui::Color32::BLACK,
								),
							);
							ciz.circle_filled(pivot + ofs, 3.0, sari);
						}
					}
				}
				Arac::Clip => {
					if let Some(r) = t.clip {
						let renk = if t.iclip {
							egui::Color32::from_rgb(255, 150, 60)
						} else {
							sari
						};
						let k = [
							crate::visual_geom::ass_to_ekran(r.0, r.1, &e),
							crate::visual_geom::ass_to_ekran(r.2, r.1, &e),
							crate::visual_geom::ass_to_ekran(r.2, r.3, &e),
							crate::visual_geom::ass_to_ekran(r.0, r.3, &e),
						]
						.map(|(x, y)| egui::pos2(x, y));
						let dolgu = egui::Color32::from_rgba_unmultiplied(
							renk.r(),
							renk.g(),
							renk.b(),
							20,
						);
						ciz.rect_filled(
							egui::Rect::from_two_pos(k[0], k[2]),
							0.0,
							dolgu,
						);
						for i in 0..4 {
							ciz.line_segment(
								[k[i], k[(i + 1) % 4]],
								egui::Stroke::new(1.8, renk),
							);
						}
						for c in k {
							ciz.circle_filled(c, 7.0, renk);
							ciz.circle_stroke(
								c,
								7.0,
								egui::Stroke::new(
									1.0,
									egui::Color32::BLACK,
								),
							);
						}
					}
				}
				Arac::Vektor => {
					if t.serbest.len() > 1 {
						let cizgi = t.serbest.iter().map(|p| {
							let (x, y) = crate::visual_geom::ass_to_ekran(p.0, p.1, &e);
							egui::pos2(x, y)
						}).collect();
						ciz.add(egui::Shape::line(cizgi, egui::Stroke::new(1.8, sari)));
					}
					if let Some(pts) = t.vektor.as_ref() {
						let ekran: Vec<egui::Pos2> = pts
							.iter()
							.map(|(x, y)| {
								let (sx, sy) =
									crate::visual_geom::ass_to_ekran(
										*x, *y, &e,
									);
								egui::pos2(sx, sy)
							})
							.collect();
						let tag = if t.iclip { "iclip" } else { "clip" };
						if let Some(segments) = ass_tags::clip_segments(&metin, tag) {
							let stroke = egui::Stroke::new(1.8, sari);
							let controls = egui::Stroke::new(0.8, sari.gamma_multiply(0.6));
							let mut offset = 0;
							let mut previous = None;
							let mut first = None;
							for (command, count) in segments {
								let Some(points) = ekran.get(offset..offset + count) else { break };
								offset += count;
								match command {
									'm' | 'n' => {
										previous = points.first().copied();
										first = previous;
									}
									'b' => for curve in points.chunks_exact(3) {
										if let Some(start) = previous {
											ciz.add(egui::epaint::CubicBezierShape::from_points_stroke(
												[start, curve[0], curve[1], curve[2]], false,
												egui::Color32::TRANSPARENT, stroke,
											));
											ciz.line_segment([start, curve[0]], controls);
											ciz.line_segment([curve[1], curve[2]], controls);
										}
										previous = Some(curve[2]);
									},
									'c' => if let (Some(start), Some(end)) = (previous, first) {
										ciz.line_segment([start, end], controls);
									},
									_ => for &point in points {
										if let Some(start) = previous {
											ciz.line_segment([start, point], if command == 'l' { stroke } else { controls });
										}
										previous = Some(point);
									},
								}
							}
						} else if ekran.len() >= 2 {
							for i in 0..ekran.len() {
								ciz.line_segment(
									[
										ekran[i],
										ekran[(i + 1)
											% ekran.len()],
									],
									egui::Stroke::new(1.8, sari),
								);
							}
						}
						for (i, c) in ekran.iter().enumerate() {
							let aktif = t.vektor_surukle == Some(i);
							let r = if aktif { 9.0 } else { 6.0 };
							ciz.circle_filled(*c, r, sari);
							ciz.circle_stroke(
								*c,
								r,
								egui::Stroke::new(
									1.0,
									egui::Color32::BLACK,
								),
							);
						}
						if ekran.len() >= 4 {
							// ilk nokta halkası: kapalı vektör başlangıcı
							ciz.circle_stroke(
								ekran[0],
								11.0,
								egui::Stroke::new(1.2, sari),
							);
						}
					}
				}
				Arac::Perspektif => {
					if let Some(edit) = &t.perspective { edit.ciz(&ciz, &e); }
				}
				Arac::XY => {
					let kose: Vec<egui::Pos2> = [
						bb.left_top(),
						bb.right_top(),
						bb.right_bottom(),
						bb.left_bottom(),
					]
					.into_iter()
					.collect();
					let renk = egui::Color32::from_rgb(110, 190, 255);
					for i in 0..4 {
						ciz.line_segment(
							[kose[i], kose[(i + 1) % 4]],
							egui::Stroke::new(1.2, renk),
						);
					}
					ciz.circle_filled(bb.center(), 3.0, renk);
					let metin_xy = format!(
						"XY  frx {:.0}°  fry {:.0}°",
						t.frx, t.fry
					);
					ciz.text(
						bb.left_top() + egui::vec2(4.0, -16.0),
						egui::Align2::LEFT_BOTTOM,
						metin_xy,
						egui::FontId::proportional(12.0),
						renk,
					);
				}
			}
			if let Some(hata) = &t.hata {
				ui.label(RichText::new(format!("typeset: {hata}")).weak());
			}
			out
		};
		if let Some(yanit) = sag_tik { self.video_sag_tik(&yanit); }
		let metin_degisti = commit.is_some();
		if let Some(yeni) = commit {
			self.typeset_yay(sec, yeni);
		}
		if let Some(duzlem) = yeni_duzlem { self.duzlemi_kaydet(sec, duzlem, metin_degisti); }
	}

	/// Dış düzlemi satırın ek verisine yazar; metinle birlikte değiştiyse aynı
	/// geri alma adımına girer.
	fn duzlemi_kaydet(&mut self, satir: usize, duzlem: [(f64, f64); 4], metin_degisti: bool) {
		let Some(h) = self.handle else { return };
		if perspektif::duzlem_oku(h, satir) == Some(duzlem) { return; }
		if !metin_degisti {
			self.son_an = None;
			if !self.an_tut(None) { return; }
		}
		if let Err(hata) = perspektif::duzlem_yaz(h, satir, duzlem) { self.note = hata; }
	}

	/// Typeset sonucunu tek Commit olarak yaz; geri al/ileri anını tazele.
	fn typeset_uygula(&mut self, idx: usize, yeni: String) -> bool {
		let Some(h) = self.handle else {
			self.note = "typeset: açık dosya yok".into();
			return false;
		};
		self.son_an = None;
		if !self.an_tut(None) { return false; }
		match edit_line(h, idx, &yeni) {
			Ok(()) => {
				if let Some(r) = self.rows.get_mut(idx) {
					r.text = yeni.clone();
				}
				if let Some(t) = self.typeset.as_mut() {
					t.metin = yeni;
					t.son_satir = usize::MAX;
					t.son_metin.clear();
					t.clip_hazir = false;
					t.vektor_hazir = false;
					t.xy_hazir = false;
					t.oniz_sifirla();
				}
				self.oniz = Oniz::default();
				self.note = format!("typeset yazıldı: satır {}", idx + 1);
				true
			}
			Err(e) => {
				if let Some(t) = self.typeset.as_mut() {
					t.clip_hazir = false;
					t.vektor_hazir = false;
					t.xy_hazir = false;
					t.oniz_sifirla();
				}
				self.note = format!("typeset yazılamadı: {e}");
				false
			}
		}
	}

	fn load_video_metadata(&mut self, path: &str, times: bool) {
		let Some(video) = self.video.as_mut() else { return };
		let result = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|text| {
			if times {
				video.external_times = Some(crate::video_metadata::timecodes(&text, video.kareler as usize)?);
			} else {
				video.external_keys = Some(crate::video_metadata::keyframes(&text, video.kareler)?);
			}
			Ok(())
		});
		self.note = match result {
			Ok(()) => {
				self.son_kullanilana_ekle(if times { "timecode" } else { "anakare" }, path);
				if times { self.ek.zaman_yolu = path.into(); } else { self.ek.ana_kare_yolu = path.into(); }
				if times { self.stop_timeline_playback(); }
				"Video zaman dosyası yüklendi".into()
			}
			Err(e) => e,
		};
	}

	fn stop_timeline_playback(&mut self) {
		if let Some(video) = self.video.as_mut() {
			video.oynat = false;
			video.son_tik = None;
		}
		if let Some(audio) = self.audio.as_mut() {
			unsafe { velnosub_abi_audio_stop(audio.handle) };
			audio.oynatma_denendi = false;
			audio.gosterge.calinan_son = None;
			audio.konum = -1;
		}
	}

	fn video_metadata_menu(&mut self, ui: &mut egui::Ui) {
		let Some(video) = self.video.as_ref() else { return };
		let (has_times, has_keys) = (video.external_times.is_some(), video.external_keys.is_some());
		ui.menu_button("Zaman dosyaları", |menu| {
			if menu.button("Timecode aç…").clicked() {
				self.tarayici_ac(SecimTur::Timecodes);
				menu.close();
			}
			if menu.button("Keyframe aç…").clicked() {
				self.tarayici_ac(SecimTur::Keyframes);
				menu.close();
			}
			for (label, timecodes) in [("Timecode kaydet…", true), ("Keyframe kaydet…", false)] {
				if menu.button(label).clicked() {
					self.zaman_dosyasi_kaydet(timecodes);
					menu.close();
				}
			}
			if menu.add_enabled(has_times, egui::Button::new("Kaynak kare zamanlarına dön")).clicked() {
				self.video.as_mut().unwrap().external_times = None;
				self.stop_timeline_playback();
				menu.close();
			}
			if menu.add_enabled(has_keys, egui::Button::new("Kaynak ana karelerine dön")).clicked() {
				self.video.as_mut().unwrap().external_keys = None;
				menu.close();
			}
		});
	}

	#[cfg(target_os = "android")]
	fn export_video_metadata(&mut self, timecodes: bool) {
		let Some(video) = self.video.as_ref() else { return };
		let (name, values) = if timecodes { ("timecodes", video.timeline()) } else { ("keyframes", video.keyframes()) };
		let contents = crate::video_metadata::export(values, timecodes);
		self.saf_stage(name, "txt", true, None, |path, _| std::fs::write(path, contents).map_err(|error| error.to_string()));
	}

	/// Video denetimleri (adım, oynat, ana kare, ölçek) ve oynatma zamanlayıcısı.
	/// `alta`: masaüstünde denetimler karenin altında çizilir (Aegisub düzeni).
	fn video_denetimleri(
		&mut self, ui: &mut egui::Ui, mobil: bool, compact: bool, alta: bool,
		ist: &mut VideoIstek,
	) {
		let komut = self.oynat_komutu.take();
		let Some(v) = self.video.as_mut() else { return };
		// Menü/kısayol komutu: düğmelerle aynı başlatma yolunu kullanır.
		match komut {
			Some(OynatKomutu::Duraklat) if v.oynat => {
				v.oynat = false;
				v.son_tik = None;
				ist.dur_istek = true;
			}
			Some(OynatKomutu::Tam) if !v.oynat => v.kaldigi_yerden_oynat(ist),
			Some(OynatKomutu::Satir) => v.satiri_oynat(ist),
			_ => {}
		}
		if alta {
			// Aegisub: kare arama çubuğu videonun hemen altında, tam genişlik.
			let son = (v.kareler - 1).max(0);
			let mut kare = v.frame.clamp(0, son);
			ui.spacing_mut().slider_width = (ui.available_width() - 16.0).max(80.0);
			let tepki = ui.add_enabled(son > 0, egui::Slider::new(&mut kare, 0..=son).show_value(false));
			if son > 0 && ayarlar::acik("Video/Slider/Show Keyframes") {
				let alan = tepki.rect.shrink2(egui::vec2(tepki.rect.height() * 0.5, 0.0));
				let kalem = egui::Stroke::new(1.0, ui.visuals().weak_text_color());
				let mut son_x = f32::NEG_INFINITY;
				for &ana in v.keyframes() {
					let x = egui::lerp(alan.x_range(), ana as f32 / son as f32);
					if x - son_x < 2.0 { continue; }
					son_x = x;
					ui.painter().vline(x, egui::Rangef::new(alan.bottom() - 4.0, alan.bottom()), kalem);
				}
			}
			if tepki.changed() && kare != v.frame {
				v.frame = kare;
			}
		}
		if alta {
			v.masaustu_denetimleri(ui, compact, ist);
			v.oynatma_adimi(ui, ist);
			return;
		}
		let mut geri = egui::Button::new(format!("{} geri", ikon::SKIP_PREV));
		let mut ileri = egui::Button::new(format!("ileri {}", ikon::SKIP_NEXT));
		if mobil {
			geri = geri.min_size(egui::vec2(0.0, 44.0));
			ileri = ileri.min_size(egui::vec2(0.0, 44.0));
		}
		ui.horizontal_wrapped(|su| {
			if su.add(geri).clicked() && v.frame > 0 {
				v.frame -= 1;
			}
			if su.add(ileri).clicked() && v.frame + 1 < v.kareler {
				v.frame += 1;
			}
			// Oynarken tek "Durdur"; durmuşken "Oynat" (geçerli kareden sona) ve
			// "Satırı oynat" (seçili satır). Ses hattı varsa bayrak v-blok sonrası beraber işlenir.
			let boyut = |dugme: egui::Button<'static>| if mobil { dugme.min_size(egui::vec2(0.0, 44.0)) } else { dugme };
			if v.oynat {
				if su.add(boyut(egui::Button::new(format!("{} Durdur", ikon::PAUSE)))).clicked() {
					v.oynat = false;
					v.son_tik = None;
					ist.dur_istek = true;
				}
				// Düğme yerini korur; satır kayarsa sonraki tıklama yanlış yere düşer.
				su.add_enabled(false, boyut(egui::Button::new(format!("{} Satırı oynat", ikon::PLAY))));
			} else {
				if su.add(boyut(egui::Button::new(format!("{} Oynat", ikon::PLAY))))
					.on_hover_text("Geçerli kareden videonun sonuna kadar oynat (Boşluk)")
					.clicked()
				{
					let (bas, uzun) = v.tam_oynatma_penceresi();
					v.oynatmayi_baslat(ist, bas, uzun);
				}
				if su.add(boyut(egui::Button::new(format!("{} Satırı oynat", ikon::PLAY))))
					.on_hover_text("Seçili satırın süresince oynat")
					.clicked()
				{
					v.satiri_oynat(ist);
				}
			}
			for (label, forward) in [("Önceki ana kare", false), ("Sonraki ana kare", true)]
				.into_iter().filter(|_| !compact) {
				let index = v.keyframes().partition_point(|&frame| {
					frame < v.frame || (forward && frame == v.frame)
				});
				let target = if forward { Some(index) } else { index.checked_sub(1) };
				let hedef = target.and_then(|index| v.keyframes().get(index)).copied();
				let dugme = su.add_enabled(hedef.is_some(), egui::Button::new(label).small());
				if let Some(frame) = hedef {
					if dugme.clicked() {
						v.frame = frame;
					}
				}
			}
			su.label(RichText::new(format!(
				"kare {}/{}",
				v.frame + 1, v.kareler
			)).weak());
		});
		if !compact {
			ui.horizontal_wrapped(|controls| v.olcek_secimi(controls, true));
		}
		v.oynatma_adimi(ui, ist);
	}

	fn video_icerik(&mut self, ui: &mut egui::Ui, mobil: bool, compact: bool) {
		if !compact {
			// Masaüstünde bu komutlar Video menüsündedir; satırı videoya kalır.
			if mobil { self.video_metadata_menu(ui); }
			self.typeset_arac_cubugu(ui, mobil);
		}
		// P7.1: aegisub player penceresi (aktif satır) — v-blok ÖNCESİNDEN
		// hesap (self ödünç çakışması yok)
		let (oyn_bas, oyn_son, oyn_rate, oyn_toplam) =
			self.oynat_penceresi();
		let satir_araligi = self.secili.and_then(|i| self.rows.get(i))
			.and_then(|satir| Some((ass_ms(&satir.bas).ok()?, ass_ms(&satir.son).ok()?)));
		let mut ist = VideoIstek { satir_araligi, oyn_bas, oyn_son, oyn_rate, oyn_toplam, ..Default::default() };
		let mut altyazi_ac = false;
		let alta = !mobil && !compact;
		if !alta {
			self.video_denetimleri(ui, mobil, compact, false, &mut ist);
		}

		if let Some((video_handle, texture, width, height, ms, zoom, ratio)) = self.video.as_ref()
			.map(|video| (
				video.handle, video.dok.id(), video.w, video.hgt,
				video.kare_zamani(video.frame), video.olcek_yuzdesi, video.preview_ratio,
			))
		{
			let available_height = ui.clip_rect().bottom() - ui.cursor().min.y.max(ui.clip_rect().top());
			let height_limit = if compact {
				(ui.clip_rect().height() * 0.24).min(available_height).max(1.0)
			} else {
				// Masaüstünde arama çubuğu + denetim satırı + bilgi satırı karenin altında.
				(available_height - if alta { self.ek.video_pay[2].max(100.0) } else { 28.0 }).max(72.0)
			};
			let panel = [ui.available_width().min(ui.clip_rect().width()).max(1.0), height_limit];
			// Dikey araç şeridi de paya girer; ayrı pencerenin boyu bölmeyi etkilemez.
			let bolme = self.ek.video_bolme;
			let bolme_payi = (alta && !self.ek.ayrik_video).then(|| [bolme.x - panel[0], bolme.y - available_height]);
			let size = layout::video_frame_size(
				[ratio.map_or(width as f32, |ratio| height as f32 * ratio), height as f32], panel, if compact { None } else { zoom }, ui.ctx().pixels_per_point(),
			);
			let editing = !compact && self.typeset.is_some();
			let nesil = self.handle.and_then(|h| self.oniz_hazirla(ui.ctx(), h, width, height, editing).map(|nesil| (h, nesil)));
			if let Some(video) = self.video.as_mut() {
				let (alt_durumu, hata) = video.sonuclari_al(ui.ctx(), nesil.map(|(_, nesil)| nesil));
				if nesil.is_none() { video.alt = None; }
				if let Some(durum) = alt_durumu { self.oniz.hata = durum.err(); }
				if hata.is_some() { ist.v_hata = hata; }
				// Görsel araç etkinken yalnız seçili satır çizilir; tam katman gerekmez.
				video.iste(nesil.filter(|_| !editing).map(|(h, nesil)| cozucu::AltIstek { h, nesil, ms }));
			}
			let bolge = egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::from(panel)).intersect(ui.clip_rect());
			let teker = !mobil && !ayarlar::acik("Video/Disable Scroll Zoom");
			if teker && ui.rect_contains_pointer(bolge) {
				// Aegisub: fare videodayken tekerlek ölçeği değiştirir.
				let adim: f32 = ui.input_mut(|girdi| {
					girdi.smooth_scroll_delta = egui::Vec2::ZERO;
					girdi.events.iter().filter_map(|olay| match olay {
						egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 => Some(delta.y.signum()),
						_ => None,
					}).sum()
				});
				if adim != 0.0 {
					if zoom.is_none() {
						// Sığdırılmış görüntünün gerçek ölçeğinden başla.
						let yuzde = size[1] * ui.ctx().pixels_per_point() / height as f32 * 100.0;
						if let Some(video) = self.video.as_mut() { video.olcek_yuzdesi = Some(yuzde.round().clamp(13.0, 300.0) as u16); }
					}
					self.video_yakinlastir((adim > 0.0) != ayarlar::acik("Video/Reverse Zoom"));
				}
			}
			let betik = self.script_size().unwrap_or((width as i32, height as i32));
			let scroll_source = egui::scroll_area::ScrollSource {
				mouse_wheel: !teker,
				drag: if editing {
					egui::scroll_area::DragScroll::Never
				} else {
					egui::scroll_area::DragScroll::Always
				},
				..Default::default()
			};
			if let Some([yan, ust]) = bolme_payi { self.ek.video_pay = [yan + 1.0, ust + 1.0, self.ek.video_pay[2].max(100.0)]; }
			let mut kaydirma = egui::ScrollArea::both();
			if std::mem::take(&mut self.ek.video_ortala) {
				kaydirma = kaydirma.scroll_offset(egui::vec2((size[0] - panel[0]).max(0.0), (size[1] - panel[1]).max(0.0)) * 0.5);
			}
			kaydirma
				.id_salt(("video-frame", video_handle))
				.max_width(panel[0])
				.max_height(panel[1])
				.scroll_source(scroll_source)
				.show(ui, |frame| {
					let rect = frame.horizontal(|row| {
						if compact {
							row.spacing_mut().item_spacing.x = 0.0;
							row.add_space((panel[0] - size[0]) * 0.5);
						}
						row.image((texture, egui::Vec2::from(size))).rect
					}).inner;
					if let Some(fare) = frame.input(|girdi| girdi.pointer.hover_pos())
						.filter(|&fare| rect.contains(fare) && frame.rect_contains_pointer(rect)) {
						let oran = (fare - rect.min) / rect.size();
						self.ek.video_fare = Some(((oran.x * betik.0 as f32) as i32, (oran.y * betik.1 as f32) as i32));
					}
					// Orta düğme, araç açıkken de görüntüyü kaydırır.
					if frame.rect_contains_pointer(rect) && frame.input(|girdi| girdi.pointer.middle_down()) {
						frame.scroll_with_delta(frame.input(|girdi| girdi.pointer.delta()));
					}
					if editing {
						self.typeset_cek(frame, rect, width, height, ms);
					} else if let Some((katman, yer)) = self.video.as_ref().and_then(|video| video.alt.as_ref()) {
						let yer = egui::Rect::from_min_max(rect.lerp_inside(yer.min.to_vec2()), rect.lerp_inside(yer.max.to_vec2()));
						frame.painter().image(
							katman.id(), yer,
							egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
							Color32::WHITE,
						);
					}
					if !compact && !mobil && !editing {
						let yanit = frame.interact(rect, frame.scope_id().with("arti-imlec"), egui::Sense::click());
						if !self.ek.arti_gizli { self.arti_imlec(frame, &yanit, rect, betik); }
						self.video_sag_tik(&yanit);
					}
					if !compact && ayarlar::acik("Video/Overscan Mask") {
						// Eylem güvenli alanının (%5) dışı kararır, yazı güvenli alanı (%10) çizgiyle görünür.
						let ic = rect.shrink2(rect.size() * 0.05);
						for serit in [
							egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), ic.top())),
							egui::Rect::from_min_max(egui::pos2(rect.left(), ic.bottom()), rect.max),
							egui::Rect::from_min_max(egui::pos2(rect.left(), ic.top()), ic.left_bottom()),
							egui::Rect::from_min_max(ic.right_top(), egui::pos2(rect.right(), ic.bottom())),
						] { frame.painter().rect_filled(serit, 0.0, Color32::from_black_alpha(110)); }
						frame.painter().rect_stroke(rect.shrink2(rect.size() * 0.1), 0.0,
							egui::Stroke::new(1.0, Color32::from_white_alpha(140)), egui::StrokeKind::Inside);
					}
				});
			if self.handle.is_some() {
				if let Some(error) = &self.oniz.hata {
					ui.label(RichText::new(error).weak());
				}
			}
		}

		let alt_bas = ui.cursor().min.y;
		if alta {
			self.video_denetimleri(ui, mobil, compact, true, &mut ist);
		}
		if let Some(v) = self.video.as_ref().filter(|_| !compact) {
			ui.label(RichText::new(if v.oynat || v.coz_ms > 0 {
				// P6.5: oynatma/decode kanıtı — kare ilerliyorsa görünür
				format!("{} · oynatma: {} ms/kare", v.info, v.coz_ms)
			} else {
				v.info.clone()
			}).weak());
			// Dar bölmede denetimler alt satıra kayar; bölme onlara da yer ayırır.
			if alta && !self.ek.ayrik_video { self.ek.video_pay[2] = (ui.cursor().min.y - alt_bas + 2.0).max(100.0); }
			// Masaüstünde Dosya menüsünde.
			altyazi_ac = !self.ek.masaustu && v.altyazi_akisi > 0
				&& ui.button(format!("Videodan altyazı aç… ({} akış)", v.altyazi_akisi)).clicked();
			ui.add_space(4.0);
		}
		if let Some(e) = ist.v_hata {
			self.note = format!("video doku hatası: {e}");
		}
		// P6.4: berabence — oynat/dur tetikleri SES hattına da dokunur
		// (aynı çerçeve; senkron garantisi yok — fare-deneysel kural)
		if ist.dur_istek {
			if let Some(a) = self.audio.as_ref() {
				unsafe {
					velnosub_abi_audio_stop(a.handle);
				}
			}
		}
		if ist.oynat_istek {
			if let Some(a) = self.audio.as_mut() {
				// P7.1: ses = aktif satır penceresinden başlar (d0 örnek
				// ofseti, aegisub "satırı oynat"); video karesi izler.
				// P6.4'ün 5-sn kesiti bitti: pencere döngüde gerçek.
				let d0 = ist.oynat_d0ornek.min(a.toplam.max(0));
				let adet = ist.oynat_adet.min((a.toplam - d0).max(0));
				if adet > 0 {
					let rc = unsafe {
						velnosub_abi_audio_play(a.handle, d0, adet)
					};
					a.oynatma_denendi = true;
					// Bu ses videonundur; önceki seçimin bitişi izlenmez.
					a.gosterge.calinan_son = None;
					a.ses_durum = if rc == 0 {
						"oynatma istendi".into()
					} else {
						format!("oynatma olmadı: {}", last_error())
					};
				}
			}
		}
		if altyazi_ac { self.videodan_altyazi_ac(); }
	}

	fn ses_icerik(&mut self, ui: &mut egui::Ui, mobil: bool) {
		// Ses paneli durumu `self.audio` içinde; satır zamanı yazımı ve video
		// fps'i için `self`e de erişmek gerektiğinden kol geçici olarak alınır.
		if !mobil { self.ses_paneli(ui); return; }
		let Some(mut a) = self.audio.take() else { return };
		self.ses_govde(ui, &mut a);
		self.audio = Some(a);
	}

	fn ses_govde(
		&mut self,
		ui: &mut egui::Ui,
		a: &mut AudioSection,
	) {
		ui.add_space(4.0);
		let satir_zaman = self
			.secili
			.and_then(|i| self.rows.get(i).map(|r| (i, r.bas.clone(), r.son.clone())))
			.and_then(|(i, b, s)| Some((i, ass_ms(&b).ok()?, ass_ms(&s).ok()?)));

		self.ses_oynatma_yokla(a);
		if a.oynatma_denendi {
			ui.ctx()
				.request_repaint_after(std::time::Duration::from_millis(33));
		}

		self.ses_arac_cubugu(ui, a, 44.0, satir_zaman);

		let genislik = ui.available_width().max(1.0);
		let yuk = 104.0;
		let (rul, rul_yanit) = ui.allocate_exact_size(
			egui::vec2(genislik, 14.0),
			egui::Sense::click_and_drag(),
		);
		let (dik, yanit) = ui.allocate_exact_size(
			egui::vec2(genislik, yuk),
			egui::Sense::click_and_drag(),
		);

		let zemin = ui.visuals().extreme_bg_color;
		ui.painter().rect_filled(rul, 2.0, zemin);
		ui.painter().rect_filled(dik, 2.0, ui.visuals().faint_bg_color);
		// cetvel çentikleri
		for i in 0..=8 {
			let x = rul.left() + rul.width() * (i as f32 / 8.0);
			let uzun = if i % 2 == 0 { 5.0 } else { 3.0 };
			ui.painter().line_segment(
				[
					egui::pos2(x, rul.bottom() - uzun),
					egui::pos2(x, rul.bottom()),
				],
				egui::Stroke::new(1.0, egui::Color32::from_gray(90)),
			);
		}

		// --- gezinme: cetvel sürükle = kaydır; tekerlek/pinch = imleç
		// altında yakınlaştır ---
		let mut g = ses_gorunum(a, genislik);
		if rul_yanit.dragged() {
			// `drag_delta()` sürükleme başından bu yana toplam deltadır;
			// her karede tekrar uygulanırsa görünüm hızlanır. Karelik
			// işaretçi deltasını kullan.
			let dx = ui.input(|i| i.pointer.delta().x);
			crate::audio_timing::kaydir(&mut g, dx, a.toplam);
			ses_gorunum_uygula(a, g);
		}
		if rul_yanit.clicked() {
			if let Some(p) = rul_yanit.interact_pointer_pos() {
				a.imlec = crate::audio_timing::px_to_ornek(
					p.x - dik.left(),
					&g,
				);
				a.imlec = a.imlec.clamp(0, a.toplam);
				a.secim = None;
			}
		}
		if rul_yanit.hovered() || yanit.hovered() {
			let (zd, sd) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
			let mut carpan = zd as f64;
			if sd != egui::Vec2::ZERO {
				if ayarlar::acik("Audio/Wheel Default to Zoom") {
					// tekerlek: yukarı = yakınlaş, aşağı = uzaklaş
					carpan *= (sd.y as f64 * 0.0025).exp();
				} else {
					crate::audio_timing::kaydir(&mut g, sd.x + sd.y, a.toplam);
					ses_gorunum_uygula(a, g);
				}
				ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
			}
			if (carpan - 1.0).abs() > 1e-4 {
				let p = ui.input(|i| i.pointer.hover_pos());
				let capa = p
					.map(|p| (p.x - dik.left()).clamp(0.0, genislik))
					.unwrap_or(genislik * 0.5);
				crate::audio_timing::zoom_merkez(
					&mut g,
					carpan,
					capa,
					a.toplam,
				);
				ses_gorunum_uygula(a, g);
			}
		}

		// --- gövde: tıkla = imleç, sürükle = seçim ---
		let g = ses_gorunum(a, genislik);
		let isaretler = self.ses_isaretleri(a);
		let menzil = (ayarlar::sayi("Audio/Snap/Distance") as f64 * a.adet as f64 / f64::from(genislik)) as u64;
		let yapis = |ornek: i64| {
			// Shift, yapışma ayarını geçici olarak tersine çevirir (Aegisub).
			if ayarlar::acik("Audio/Snap/Enable") == ui.input(|i| i.modifiers.shift) { return ornek; }
			isaretler.iter().map(|&(yer, _)| yer).filter(|yer| yer.abs_diff(ornek) <= menzil)
				.min_by_key(|yer| yer.abs_diff(ornek)).unwrap_or(ornek)
		};
		if yanit.drag_started() {
			if let Some(p) = yanit.interact_pointer_pos() {
				let s = crate::audio_timing::px_to_ornek(
					p.x - dik.left(),
					&g,
				)
				.clamp(0, a.toplam);
				let s = yapis(s);
				a.surukleme = Some(s);
				a.secim = Some((s, s));
				a.imlec = s;
			}
		}
		if yanit.dragged() {
			if let Some(anchor) = a.surukleme {
				if let Some(p) = yanit.interact_pointer_pos() {
					let s = crate::audio_timing::px_to_ornek(
						p.x - dik.left(),
						&g,
					)
					.clamp(0, a.toplam);
					let s = yapis(s);
					a.secim = Some(crate::audio_timing::secim_normalize(anchor, s));
					a.imlec = s;
				}
			}
		}
		if yanit.drag_stopped() {
			a.surukleme = None;
			if let Some((b, s)) = a.secim {
				if s <= b {
					a.secim = None;
				} else if let Some((idx, ..)) = satir_zaman.filter(|_| ayarlar::acik("Audio/Auto/Commit")) {
					let (bas, son) = (ornek_ms(b, a.rate), ornek_ms(s, a.rate));
					self.satirlari_duzenle(vec![idx], "Zaman işlendi", |_, satir| { satir.bas = bas; satir.son = son; });
					a.secim = None;
					self.ses_isle(None, false);
				}
			}
		}
		if yanit.clicked() {
			if let Some(p) = yanit.interact_pointer_pos() {
				a.imlec = crate::audio_timing::px_to_ornek(
					p.x - dik.left(),
					&g,
				)
				.clamp(0, a.toplam);
				a.secim = None;
			}
		}
		// Sağ tık bitişi koyar (Aegisub); başlangıç seçimden, yoksa satırdan gelir.
		if yanit.secondary_clicked() {
			if let Some(p) = yanit.interact_pointer_pos() {
				let son = yapis(crate::audio_timing::px_to_ornek(p.x - dik.left(), &g).clamp(0, a.toplam));
				let bas = a.secim.map(|(bas, _)| bas).or(satir_zaman.map(|(_, bas, _)| ms_ornek(bas, a.rate)));
				if let Some(bas) = bas.filter(|&bas| bas < son) { a.secim = Some((bas, son)); }
			}
		}

		// --- seçili satırın başlangıç/bitiş tutamaçları (bırakınca yaz) ---
		if let Some((idx, bas_ms, son_ms)) = satir_zaman {
			let bas_sabit = ms_ornek(bas_ms, a.rate).clamp(0, a.toplam);
			let son_sabit = ms_ornek(son_ms, a.rate).clamp(0, a.toplam);
			let bas_konum = a.tut_bas.unwrap_or(bas_sabit);
			let son_konum = a.tut_son.unwrap_or(son_sabit);
			let bx = dik.left() + crate::audio_timing::ornek_to_px(bas_konum, &g);
			let sx = dik.left() + crate::audio_timing::ornek_to_px(son_konum, &g);
			// Çizginin her yerinden tutulur, yalnız üstteki etiketten değil.
			let bas_tut = egui::Rect::from_x_y_ranges(bx - 6.0..=bx + 6.0, dik.y_range());
			// Çizginin her yerinden tutulur, yalnız üstteki etiketten değil.
			let son_tut = egui::Rect::from_x_y_ranges(sx - 6.0..=sx + 6.0, dik.y_range());
			let sag = a.d0.saturating_add(a.adet);
			let yb = (bas_konum >= a.d0 && bas_konum <= sag).then(|| {
				ui.interact(
					bas_tut,
					ui.scope_id().with(("ses-tut-bas", idx)),
					egui::Sense::drag(),
				)
			});
			let ys = (son_konum >= a.d0 && son_konum <= sag).then(|| {
				ui.interact(
					son_tut,
					ui.scope_id().with(("ses-tut-son", idx)),
					egui::Sense::drag(),
				)
			});
			if let Some(yb) = yb {
				if yb.drag_started() {
					a.tut_bas = Some(bas_sabit);
				}
				if yb.dragged() {
					if let Some(p) = yb.interact_pointer_pos() {
						a.tut_bas = Some(yapis(
							crate::audio_timing::px_to_ornek(
								p.x - dik.left(),
								&g,
							)
							.clamp(0, a.toplam),
						));
					}
				}
				if yb.drag_stopped() {
					if let Some(v) = a.tut_bas.take() {
						self.ses_tut_birak(a, idx, true, v);
					}
				}
				if yb.clicked() {
					a.imlec = bas_sabit;
				}
			}
			if let Some(ys) = ys {
				if ys.drag_started() {
					a.tut_son = Some(son_sabit);
				}
				if ys.dragged() {
					if let Some(p) = ys.interact_pointer_pos() {
						a.tut_son = Some(yapis(
							crate::audio_timing::px_to_ornek(
								p.x - dik.left(),
								&g,
							)
							.clamp(0, a.toplam),
						));
					}
				}
				if ys.drag_stopped() {
					if let Some(v) = a.tut_son.take() {
						self.ses_tut_birak(a, idx, false, v);
					}
				}
				if ys.clicked() {
					a.imlec = son_sabit;
				}
			}
		}

		// --- görünür aralık: spektrum (önbellekli) veya dalga ---
		let mut spek_cizildi = false;
		if a.mod_ == SesMod::Spektrum {
			let cols = ((genislik * 0.5).round() as i32).clamp(1, 192);
			if ses_spek_hazirla(ui.ctx(), a, cols, 96) {
				spek_cizildi = true;
			}
		}
		if spek_cizildi {
			if let Some(dok) = a.spek_doku.as_ref() {
				ui.painter().image(
					dok.id(),
					dik,
					egui::Rect::from_min_max(
						egui::pos2(0.0, 0.0),
						egui::pos2(1.0, 1.0),
					),
					egui::Color32::WHITE,
				);
			}
		} else {
			ses_dalga_ciz(ui.painter(), a, dik, &g);
		}

		// --- katmanlar: seçim, imleç, oynatma başı, satır tutamaçları ---
		let boya = ui.painter();
		for &(ornek, renk) in isaretler.iter().filter(|&&(ornek, _)| ornek >= a.d0 && ornek <= a.d0 + a.adet) {
			if let Some(renk) = renk {
				boya.vline(dik.left() + crate::audio_timing::ornek_to_px(ornek, &g), dik.y_range(), egui::Stroke::new(1.0, renk));
			}
		}
		if let Some((b, s)) = a.secim {
			if s > b {
				let x1 = dik.left() + crate::audio_timing::ornek_to_px(b, &g);
				let x2 = dik.left() + crate::audio_timing::ornek_to_px(s, &g);
				let sec = egui::Rect::from_min_max(
					egui::pos2(x1, dik.top()),
					egui::pos2(x2, dik.bottom()),
				);
				boya.rect_filled(
					sec,
					0.0,
					egui::Color32::from_rgba_unmultiplied(80, 170, 240, 46),
				);
				for x in [x1, x2] {
					boya.line_segment(
						[
							egui::pos2(x, dik.top()),
							egui::pos2(x, dik.bottom()),
						],
						egui::Stroke::new(
							1.0,
							egui::Color32::from_rgba_unmultiplied(120, 190, 255, 180),
						),
					);
				}
			}
		}
		let imlec_x = dik.left() + crate::audio_timing::ornek_to_px(a.imlec, &g);
		if a.imlec >= a.d0 && a.imlec <= a.d0 + a.adet {
			boya.line_segment(
				[
					egui::pos2(imlec_x, dik.top()),
					egui::pos2(imlec_x, dik.bottom()),
				],
				egui::Stroke::new(1.5, egui::Color32::from_rgb(245, 205, 80)),
			);
		}
		if a.konum >= 0 && a.konum >= a.d0 && a.konum <= a.d0 + a.adet {
			let x = dik.left() + crate::audio_timing::ornek_to_px(a.konum, &g);
			boya.line_segment(
				[
					egui::pos2(x, dik.top()),
					egui::pos2(x, dik.bottom()),
				],
				egui::Stroke::new(1.5, ayarlar::renk("Colour/Audio Display/Play Cursor")
					.unwrap_or(egui::Color32::from_rgb(90, 230, 140))),
			);
		}
		if let Some((_idx, bas_ms, son_ms)) = satir_zaman {
			let bas_sabit = ms_ornek(bas_ms, a.rate).clamp(0, a.toplam);
			let son_sabit = ms_ornek(son_ms, a.rate).clamp(0, a.toplam);
			let bas = a.tut_bas.unwrap_or(bas_sabit);
			let son = a.tut_son.unwrap_or(son_sabit);
			for (ornek, ad, renk) in [
				(bas, "B", ayarlar::renk("Colour/Audio Display/Line boundary Start").unwrap_or(egui::Color32::from_rgb(255, 170, 70))),
				(son, "S", ayarlar::renk("Colour/Audio Display/Line boundary End").unwrap_or(egui::Color32::from_rgb(190, 120, 255))),
			] {
				if ornek < a.d0 || ornek > a.d0 + a.adet {
					continue;
				}
				let x = dik.left() + crate::audio_timing::ornek_to_px(ornek, &g);
				boya.line_segment(
					[
						egui::pos2(x, dik.top()),
						egui::pos2(x, dik.bottom()),
					],
					egui::Stroke::new(1.0, renk),
				);
				let tut = egui::Rect::from_center_size(
					egui::pos2(x, dik.top() + 8.0),
					egui::vec2(15.0, 14.0),
				);
				boya.rect_filled(tut, 2.0, renk);
				boya.text(
					tut.center(),
					egui::Align2::CENTER_CENTER,
					ad,
					egui::FontId::proportional(9.0),
					egui::Color32::BLACK,
				);
			}
		}

		{
			ui.add_space(2.0);
			ui.horizontal_wrapped(|h| {
				match a.secim {
					Some((b, s)) => h.label(format!(
						"seçim {}–{} ms",
						ornek_ms(b, a.rate),
						ornek_ms(s, a.rate)
					)),
					None => h.label("seçim yok"),
				};
				h.label(format!("imleç {} ms", ornek_ms(a.imlec, a.rate)));
				if let Some((_, b, s)) = satir_zaman {
					h.label(format!("satır {b}–{s} ms"));
				} else {
					h.label("satır seç");
				}
			});
			ui.label(RichText::new(&a.info).weak());
			ui.label(RichText::new(&a.ses_durum).weak());
			if a.secim.is_none() || satir_zaman.is_none() {
				ui.label(
					RichText::new(
						"Başlat/Bitir için dalgada seçim yap ve grid'den satır seç.",
					)
					.weak(),
				);
			}
			if let Some(e) = &a.spek_hata {
				ui.label(
					RichText::new(format!("spektrum: {e}"))
						.color(egui::Color32::from_rgb(220, 120, 90)),
				);
			}
		}
		// Oynatma bu karede araç çubuğundan başladıysa yukarıdaki erken
		// istek kaçırılır; kare sonunda da iste.
		if a.oynatma_denendi {
			ui.ctx()
				.request_repaint_after(std::time::Duration::from_millis(33));
		}
	}

	/// Görünür aralıktaki işaretler: (örnek, çizim rengi). Rengi `None` olan
	/// yalnız yapışma noktasıdır.
	fn ses_isaretleri(&self, a: &AudioSection) -> Vec<(i64, Option<Color32>)> {
		let mut cikti = Vec::new();
		let gorunur = |ornek: i64| ornek >= a.d0 && ornek <= a.d0 + a.adet;
		if let Some(video) = &self.video {
			let ciz = ayarlar::acik("Audio/Display/Draw/Keyframes in Dialogue Mode");
			let renk = ayarlar::renk("Colour/Audio Display/Keyframe").unwrap_or(Color32::from_rgba_unmultiplied(230, 90, 190, 150));
			let kareler = video.keyframes();
			let ilk = kareler.partition_point(|&kare| ms_ornek(video.kare_zamani(kare).into(), a.rate) < a.d0);
			cikti.extend(kareler[ilk..].iter().map(|&kare| ms_ornek(video.kare_zamani(kare).into(), a.rate))
				.take_while(|&ornek| gorunur(ornek)).map(|ornek| (ornek, ciz.then_some(renk))));
			if ayarlar::acik("Audio/Display/Draw/Video Position") {
				let yer = ms_ornek(video.kare_zamani(video.frame).into(), a.rate);
				if gorunur(yer) { cikti.push((yer, Some(Color32::from_rgba_unmultiplied(255, 255, 255, 150)))); }
			}
		}
		let Some(aktif) = self.secili else { return cikti };
		let kip = ayarlar::sayi("Audio/Inactive Lines Display Mode");
		let aralik = match kip {
			1 => aktif.saturating_sub(1)..aktif,
			2 => aktif.saturating_sub(1)..(aktif + 2).min(self.rows.len()),
			3 => 0..self.rows.len(),
			_ => return cikti,
		};
		let renk = ayarlar::renk("Colour/Audio Display/Line Boundary Inactive Line").unwrap_or(Color32::from_rgba_unmultiplied(170, 170, 170, 130));
		for row in self.rows.get(aralik).unwrap_or_default().iter().filter(|row| !row.yorum && Some(row.id) != self.rows.get(aktif).map(|row| row.id)) {
			for saat in [&row.bas, &row.son] {
				let ornek = ms_ornek(ass_ms(saat).unwrap_or(0), a.rate);
				if gorunur(ornek) { cikti.push((ornek, Some(renk))); }
			}
		}
		cikti
	}

	/// Mobil sekmenin ses araç çubuğu.
	fn ses_arac_cubugu(
		&mut self,
		ui: &mut egui::Ui,
		a: &mut AudioSection,
		hedef: f32,
		satir: Option<(usize, i64, i64)>,
	) {
		let gen = ui.available_width().max(1.0);
		let capa = gen * 0.5;
		let secim = a.secim.filter(|(b, s)| s > b);
		ui.horizontal_wrapped(|h| {
			for (mod_, ad) in [(SesMod::Dalga, "Dalga"), (SesMod::Spektrum, "Spektrum")]
			{
				if h
					.add(
						egui::Button::new(ad)
							.selected(a.mod_ == mod_)
							.min_size(egui::vec2(0.0, hedef)),
					)
					.clicked()
				{
					a.mod_ = mod_;
				}
			}
			h.separator();
			if h
				.add(egui::Button::new("−").min_size(egui::vec2(26.0, hedef)))
				.clicked()
			{
				let mut g = ses_gorunum(a, gen);
				crate::audio_timing::zoom_merkez(&mut g, 0.5, capa, a.toplam);
				ses_gorunum_uygula(a, g);
			}
			if h
				.add(egui::Button::new("+").min_size(egui::vec2(26.0, hedef)))
				.clicked()
			{
				let mut g = ses_gorunum(a, gen);
				crate::audio_timing::zoom_merkez(&mut g, 2.0, capa, a.toplam);
				ses_gorunum_uygula(a, g);
			}
			if h
				.add(egui::Button::new("Sığdır").min_size(egui::vec2(0.0, hedef)))
				.clicked()
			{
				a.d0 = 0;
				a.adet = a.toplam.max(1);
			}
			h.separator();
			if h
				.add(egui::Button::new(ikon::ARROW_BACK).min_size(egui::vec2(26.0, hedef)))
				.clicked()
			{
				let mut g = ses_gorunum(a, gen);
				crate::audio_timing::kaydir(&mut g, gen * 0.5, a.toplam);
				ses_gorunum_uygula(a, g);
			}
			if h
				.add(egui::Button::new(ikon::ARROW_FWD).min_size(egui::vec2(26.0, hedef)))
				.clicked()
			{
				let mut g = ses_gorunum(a, gen);
				crate::audio_timing::kaydir(&mut g, -gen * 0.5, a.toplam);
				ses_gorunum_uygula(a, g);
			}
			h.separator();
			if h
				.add_enabled(
					secim.is_some(),
					egui::Button::new(format!("{} seçim", ikon::PLAY))
						.min_size(egui::vec2(0.0, hedef)),
				)
				.clicked()
			{
				if let Some((b, s)) = secim {
					self.ses_oynat(a, b, s - b);
				}
			}
			if h
				.add(egui::Button::new(format!("{} imleç", ikon::PLAY)).min_size(egui::vec2(0.0, hedef)))
				.clicked()
			{
				self.ses_imlecten_oynat(a);
			}
			if h
				.add(egui::Button::new(ikon::STOP).min_size(egui::vec2(0.0, hedef)))
				.clicked()
			{
				self.ses_durdur(a);
			}
			h.separator();
			let yazilabilir = secim.is_some() && satir.is_some();
			if h
				.add_enabled(
					yazilabilir,
					egui::Button::new("Başlat")
						.min_size(egui::vec2(0.0, hedef)),
				)
				.clicked()
			{
				if let (Some((b, _)), Some((idx, _, son))) = (secim, satir) {
					self.ses_sinir_yaz(a, idx, true, b, son);
				}
			}
			if h
				.add_enabled(
					yazilabilir,
					egui::Button::new("Bitir")
						.min_size(egui::vec2(0.0, hedef)),
				)
				.clicked()
			{
				if let (Some((_, s)), Some((idx, bas, _))) = (secim, satir) {
					self.ses_sinir_yaz(a, idx, false, bas, s);
				}
			}
			if h
				.add(
					egui::Button::new("Kareye oturt")
						.min_size(egui::vec2(0.0, hedef)),
				)
				.clicked()
			{
				self.ses_kareye_oturt(a, satir);
			}
			h.checkbox(&mut a.takip, "takip");
			if self.ses_win
				&& h
					.add(egui::Button::new("Küçült").min_size(egui::vec2(0.0, hedef)))
					.clicked()
			{
				self.ses_win = false;
			}
		});
	}

	/// Oynatma durumunu yokla; takip açıksa oynatma başını görünür aralıkta tut.
	fn ses_oynatma_yokla(&mut self, a: &mut AudioSection) {
		if !a.oynatma_denendi {
			return;
		}
		let d = unsafe { velnosub_abi_audio_state(a.handle) };
		let ad = match d {
			-1 => "oynatma yok",
			4 => "hazırlanıyor",
			0 => "oynatılıyor",
			1 => "boşalma",
			2 => "hata",
			_ => "bilinmeyen",
		};
		if d == 0 || d == 1 {
			let p = unsafe { velnosub_abi_audio_position(a.handle) };
			if p >= 0 {
				a.konum = p;
				a.imlec = p.clamp(0, a.toplam);
			}
			if d == 0 && a.takip && !self.ek.masaustu {
				// Sayfa %80'i: her karede yeniden hesaplamak yerine ancak
				// oynatma başı görünür aralıktan çıkınca kaydır.
				let sag = a.d0.saturating_add(a.adet);
				if a.konum >= 0 && (a.konum < a.d0 || a.konum > sag) {
					let adet = a.adet.max(1);
					let maks = (a.toplam - adet).max(0);
					a.d0 = (a.konum - adet * 4 / 5).clamp(0, maks);
				}
			}
		}
		if d == 1 {
			a.oynatma_denendi = false;
			a.ses_durum = "oynatma bitti".into();
		} else if d == 2 || d == -1 {
			a.oynatma_denendi = false;
			a.ses_durum = format!("durum {d} — {ad}");
		} else if d == 0 || d == 1 || d == 4 {
			a.ses_durum = if a.konum >= 0 {
				format!(
					"durum {d} — {ad} — {} ms",
					ornek_ms(a.konum, a.rate)
				)
			} else {
				format!("durum {d} — {ad}")
			};
		}
	}

	fn ses_oynat(&mut self, a: &mut AudioSection, bas: i64, adet: i64) {
		if a.toplam <= 0 {
			self.note = "ses yok".into();
			return;
		}
		let bas = bas.clamp(0, a.toplam - 1);
		let son = bas.saturating_add(adet.max(0)).min(a.toplam);
		if son <= bas {
			self.note = "oynatma aralığı boş".into();
			return;
		}
		paneller::ses_duzeyini_yukle();
		a.gosterge.calinan_son = None;
		let rc = unsafe { velnosub_abi_audio_play(a.handle, bas, son - bas) };
		if rc == 0 {
			a.oynatma_denendi = true;
			a.konum = bas;
			a.takip = true;
			a.ses_durum = format!(
				"oynatma {}–{} ms",
				ornek_ms(bas, a.rate),
				ornek_ms(son, a.rate)
			);
		} else {
			a.oynatma_denendi = false;
			a.konum = -1;
			a.ses_durum = format!("oynatma olmadı: {}", last_error());
			self.note = a.ses_durum.clone();
		}
	}

	fn ses_imlecten_oynat(&mut self, a: &mut AudioSection) {
		if a.toplam <= 0 {
			self.note = "ses yok".into();
			return;
		}
		if a.imlec >= a.toplam {
			a.imlec = a.toplam - 1;
		}
		let adet = a.toplam - a.imlec;
		self.ses_oynat(a, a.imlec, adet);
	}

	fn ses_durdur(&mut self, a: &mut AudioSection) {
		unsafe { velnosub_abi_audio_stop(a.handle) };
		a.oynatma_denendi = false;
		a.konum = -1;
		a.ses_durum = "kesildi".into();
	}

	fn ses_zaman_yaz(
		&mut self,
		idx: usize,
		ms_bas: i64,
		ms_son: i64,
	) -> Result<(), String> {
		let h = self.handle.ok_or_else(|| "altyazı açık değil".to_string())?;
		if !self.an_tut(None) { return Err(self.note.clone()); }
		times_set(h, idx, ms_bas, ms_son)?;
		if let Some(r) = self.rows.get_mut(idx) {
			r.bas = ms_ass(ms_bas);
			r.son = ms_ass(ms_son);
		}
		Ok(())
	}

	/// "Başlat" = seçim başı, "Bitir" = seçim sonu; diğer uç satırdan gelir.
	fn ses_sinir_yaz(
		&mut self,
		a: &AudioSection,
		idx: usize,
		bas_mi: bool,
		sinir_ornek: i64,
		diger_ms: i64,
	) {
		let yeni_ms = ornek_ms(sinir_ornek.clamp(0, a.toplam), a.rate).max(0);
		let (mb, ms) = if bas_mi {
			(yeni_ms.min(diger_ms), diger_ms)
		} else {
			(diger_ms, yeni_ms.max(diger_ms))
		};
		match self.ses_zaman_yaz(idx, mb, ms) {
			Ok(()) => self.note = format!("satır {}: {mb}–{ms} ms", idx + 1),
			Err(e) => self.note = format!("zaman yazılamadı: {e}"),
		}
	}

	/// Tutamaç bırakıldı: video varsa kareye oturt, sonra tek ABI yazımı.
	fn ses_tut_birak(
		&mut self,
		a: &mut AudioSection,
		idx: usize,
		bas_mi: bool,
		ornek: i64,
	) {
		let mut hedef = ornek.clamp(0, a.toplam);
		if let Some(video) = &self.video {
			let ms = video.en_yakin_kare_zamani(ornek_ms(hedef, a.rate));
			hedef = ms_ornek(ms, a.rate).clamp(0, a.toplam);
		} else {
			self.note = "video yok, kareye oturtma kapalı".into();
		}
		let Some((mb, ms)) = self
			.rows
			.get(idx)
			.and_then(|r| Some((ass_ms(&r.bas).ok()?, ass_ms(&r.son).ok()?)))
		else {
			return;
		};
		let (yb, ys) = if bas_mi {
			(ornek_ms(hedef, a.rate).min(ms), ms)
		} else {
			(mb, ornek_ms(hedef, a.rate).max(mb))
		};
		match self.ses_zaman_yaz(idx, yb, ys) {
			Ok(()) => {
				a.imlec = hedef;
				self.note = format!("satır {}: {yb}–{ys} ms", idx + 1);
			}
			Err(e) => self.note = format!("tutamaç yazılamadı: {e}"),
		}
	}

	fn ses_kareye_oturt(
		&mut self,
		a: &mut AudioSection,
		satir: Option<(usize, i64, i64)>,
	) {
		let Some(video) = &self.video else {
			self.note = "video yok, kareye oturtma kapalı".into();
			return;
		};
		let oturt = |sample| ms_ornek(video.en_yakin_kare_zamani(ornek_ms(sample, a.rate)), a.rate);
		if let Some((idx, mb, ms)) = satir {
			let nb = oturt(ms_ornek(mb, a.rate))
			.clamp(0, a.toplam);
			let ns = oturt(ms_ornek(ms, a.rate))
			.clamp(nb, a.toplam);
			let (nb_ms, ns_ms) = (ornek_ms(nb, a.rate), ornek_ms(ns, a.rate));
			match self.ses_zaman_yaz(idx, nb_ms, ns_ms) {
				Ok(()) => {
					a.secim = Some((nb, ns));
					a.imlec = nb;
					self.note = format!("satır {} kareye oturtuldu", idx + 1);
				}
				Err(e) => self.note = format!("kareye oturtma yazılamadı: {e}"),
			}
			return;
		}
		let Some((b, s)) = a.secim else {
			a.imlec = oturt(a.imlec)
				.clamp(0, a.toplam);
			return;
		};
		let nb = oturt(b)
			.clamp(0, a.toplam);
		let ns = oturt(s)
			.clamp(nb, a.toplam);
		a.secim = Some((nb, ns));
		a.imlec = nb;
	}

	fn stil_icerik(&mut self, ui: &mut egui::Ui, _mobil: bool) {
		// P4.5: stiller şeridi — ad/font özeti + canlı boyut düzenleme
		if !self.stiller.is_empty() {
			ui.add_space(4.0);
			ui.label(
				RichText::new(format!("Stiller ({})", self.stiller.len()))
					.strong(),
			);
			if ui
				.button(format!("{} Stil Yöneticisi…", ikon::PALETTE))
				.clicked()
			{
				self.stil_win = true;
			}
			let kopya = self.stiller.clone();
			for (i, r) in kopya.iter().enumerate() {
				ui.horizontal(|ui| {
					let mut v = r.size;
					let yanit = ui.add(
						egui::DragValue::new(&mut v)
							.speed(0.5)
							.range(2.0f64..=9999.0)
							.suffix(" pts"),
					);
					if yanit.changed() {
						if let Some(h) = self.handle {
							if !self.an_tut(None) { return; }
							let rc = unsafe {
								velnosub_abi_style_edit_size(h, i as c_int, v)
							};
							if rc == 0 {
								self.stiller[i].size = v;
								self.note =
									format!("stil {}: boyut {:.1}", r.name, v);
							} else {
								self.note = format!("stil boyutu hatası: {}", last_error());
							}
						}
					}
					// font kutusu: odak kaybında ABI yazma hattı
					let mut font_dsk = r.font.clone();
					let font_yanit = ui.add(
						egui::TextEdit::singleline(&mut font_dsk).desired_width(96.0),
					);
					if font_yanit.lost_focus()
						&& font_dsk != r.font
						&& !font_dsk.trim().is_empty()
					{
						if let Some(h) = self.handle {
							let yazi = font_dsk.trim().to_string();
							let yazi_not = yazi.clone();
							if !self.an_tut(None) { return; }
							match stil_yaz(h, i as c_int, |hc| hc[1] = yazi) {
								Ok(()) => {
									self.note = format!(
										"stil {}: font {}",
										r.name, yazi_not
									);
									self.load_styles();
								}
								Err(e) => self.note = format!("stil font hatası: {e}"),
							}
						}
					}
					// ana renk: ASS <-> Color32 akışı (alpha tersi ABI'da)
					let mut renk = ass_to_color32(&r.primary)
						.unwrap_or(egui::Color32::WHITE);
					if ui
						.color_edit_button_srgba(&mut renk)
						.changed()
					{
						let ass = color32_to_ass(renk);
						if let Some(h) = self.handle {
							if !self.an_tut(None) { return; }
							match stil_yaz(h, i as c_int, |hc| hc[3] = ass.clone()) {
								Ok(()) => {
									self.note = format!("stil {}: ana renk {ass}", r.name);
									self.load_styles();
								}
								Err(e) => self.note = format!("stil renk hatası: {e}"),
							}
						}
					}
					// hiza 1..9 açılır listesi
					let eski_hiza = r.alignment;
					let mut secim = r.alignment.clamp(1, 9);
					egui::ComboBox::from_id_salt(format!("hiza{i}"))
						.selected_text(format!("\u{5c}an{secim}"))
						.width(56.0)
						.show_ui(ui, |kut| {
							for k in 0..9 {
								kut.selectable_value(
									&mut secim, k + 1,
									format!("\u{5c}an{}", k + 1),
								);
							}
						});
					if secim != eski_hiza.clamp(1, 9) {
						if let Some(h) = self.handle {
							if !self.an_tut(None) { return; }
							match stil_yaz(
								h, i as c_int,
								|hc| hc[8] = secim.to_string(),
							) {
								Ok(()) => {
									self.note =
										format!("stil {}: hiza \\an{secim}", r.name);
									self.load_styles();
								}
								Err(e) => self.note = format!("stil hiza hatası: {e}"),
							}
						}
					}
					ui.label(RichText::new(format!(
						"{} — {} · p{} s{} o{} k{} · bi{} ken[{}] kod{} ölç[{}] {}",
						r.name, r.font, r.primary, r.secondary, r.outline,
						r.shadow, r.flags, r.margins, r.encoding, r.scale, r.edge
					))
					.weak());
				});
			}
			ui.add_space(4.0);
		}
	}

	fn dialog_fields(ui: &mut egui::Ui, fd: &mut DialogSection) {
		for (i, a) in fd.alanlar.iter_mut().enumerate() {
			match a.sinif.as_str() {
				"label" => {
					ui.label(RichText::new(if a.deger.is_empty() {
						a.baslik.clone()
					} else {
						a.deger.clone()
					})
					.weak());
				}
				"edit" => {
					let gen = ui.available_width() - 120.0;
					ui.horizontal(|kut| {
						kut.label(RichText::new(&a.baslik).strong());
						kut.add(
							egui::TextEdit::singleline(&mut a.deger)
								.desired_width(gen),
						);
					});
				}
				"textbox" => {
					ui.label(RichText::new(&a.baslik).strong());
					ui.add(
						egui::TextEdit::multiline(&mut a.deger)
							.desired_rows(3),
					);
				}
				"intedit" | "floatedit" => {
					ui.horizontal(|kut| {
						kut.label(RichText::new(&a.baslik).strong());
						if a.sinif == "intedit" {
							let mut sayi =
								a.deger.parse::<i64>().unwrap_or(a.alt as i64);
							if kut.add(
								egui::DragValue::new(&mut sayi)
									.speed(1.0)
									.range(a.alt as i64..=a.ust as i64),
							).changed() {
								a.deger = sayi.to_string();
							}
						} else {
							let mut y = a.deger.parse::<f64>().unwrap_or(a.alt);
							if kut.add(
								egui::DragValue::new(&mut y)
									.speed(0.05)
									.range(a.alt..=a.ust),
							).changed() {
								a.deger = format!("{y:.2}");
							}
						}
					});
				}
				"checkbox" => {
					let mut sec = a.deger == "1";
					if ui.checkbox(&mut sec, RichText::new(&a.baslik).strong()).changed() {
						a.deger = if sec { "1".into() } else { "0".into() };
					}
				}
				"dropdown" => {
					ui.horizontal(|kut| {
						kut.label(RichText::new(&a.baslik).strong());
						egui::ComboBox::from_id_salt(format!("dsec{i}"))
							.selected_text(&a.deger)
							.show_ui(kut, |ac| {
								let secenekler: Vec<String> = a.ogeler.clone();
								for oge in secenekler {
									ac.selectable_value(
										&mut a.deger, oge.clone(), oge,
									);
								}
							});
					});
				}
				"color" | "coloralpha" => {
					ui.horizontal(|kut| {
						kut.label(RichText::new(&a.baslik).strong());
						let mut renk = ass_to_color32(&a.deger)
							.unwrap_or(egui::Color32::WHITE);
						if kut.color_edit_button_srgba(&mut renk).changed() {
							a.deger = color32_to_ass(renk);
						}
					});
				}
				_ => {
					ui.label(RichText::new(format!("? {:?}", a.sinif)).weak());
				}
			}
		}
	}

	#[cfg(target_os = "android")]
	fn stage_macro_export(&mut self, name: &str, suggested: &str) -> Result<String, String> {
		if self.macro_export.is_some() {
			return Err("Android makroları bir çalıştırmada tek çıktı dosyası kaydedebilir".into());
		}
		static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
		let cache = std::env::var_os("VELNOSUB_CACHE").map(std::path::PathBuf::from)
			.unwrap_or_else(std::env::temp_dir);
		let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
		let folder = cache.join(format!("velnosub-macro-{}-{id}", std::process::id()));
		std::fs::create_dir(&folder).map_err(|e| e.to_string())?;
		let filename = suggested.rsplit(['/', '\\']).next()
			.filter(|name| !name.is_empty() && *name != "." && *name != "..")
			.unwrap_or("makro.txt");
		let path = folder.join(filename);
		let result = path.to_string_lossy().into_owned();
		self.macro_export = Some(MacroExport { path, document: None, name: name.to_owned() });
		Ok(result)
	}

	#[cfg(target_os = "android")]
	fn finish_macro_open(&mut self, path: &str) {
		if let Some(mut form) = self.macro_form.take() {
			if let Some(field) = form.dialog.alanlar.iter_mut().find(|f| f.ad == "__velnosub_open_file") {
				field.deger = path.to_owned();
				self.submit_macro_form(form, 0);
			} else {
				self.macro_form = Some(form);
			}
		}
	}

	fn abort_macro(&mut self, form: MacroForm) {
		unsafe { velnosub_abi_macro_abort(form.token) };
		#[cfg(target_os = "android")]
		{ self.macro_export = None; }
		self.note = "Makro iptal edildi".into();
	}

	fn macro_dialog(&mut self, ctx: &egui::Context) {
		let Some(mut form) = self.macro_form.take() else { return };
		let mut selected = None;
		let mut abort = false;
		egui::Modal::new(egui::Id::unique("lua_macro_dialog")).show(ctx, |ui| {
			ui.heading(&form.name);
			egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
				Self::dialog_fields(ui, &mut form.dialog);
			});
			ui.horizontal_wrapped(|ui| {
				for (i, button) in form.dialog.dugmeler.iter().enumerate() {
					if ui.button(button).clicked() { selected = Some(i); }
				}
				if ui.button("Makroyu iptal et").clicked() { abort = true; }
			});
			ui.label(&self.note);
		});
		if abort {
			self.abort_macro(form);
			return;
		}
		let Some(button) = selected else {
			self.macro_form = Some(form);
			return;
		};
		#[cfg(target_os = "android")]
		if button == 0 {
			if form.dialog.alanlar.iter().any(|field| field.ad == "__velnosub_open_file") {
				self.macro_form = Some(form);
				self.android_belge_sec(AndroidBelge::MacroOpen, 10, "", "");
				return;
			}
			if let Some(field) = form.dialog.alanlar.iter_mut().find(|f| f.ad == "__velnosub_save_file") {
				match self.stage_macro_export(&form.name, &field.deger) {
					Ok(path) => field.deger = path,
					Err(error) => {
						self.note = error;
						self.macro_form = Some(form);
						return;
					}
				}
			}
		}
		self.submit_macro_form(form, button);
	}

	fn submit_macro_form(&mut self, form: MacroForm, button: usize) {
		for (index, field) in form.dialog.alanlar.iter().enumerate() {
			if field.sinif == "label" { continue; }
			let status = CString::new(field.deger.as_str())
				.map(|value| unsafe { velnosub_abi_dialog_set(form.dialog.handle, index as c_int, value.as_ptr()) });
			if !matches!(status, Ok(0)) {
				self.note = format!("Geçersiz form alanı: {}", field.ad);
				self.macro_form = Some(form);
				return;
			}
		}
		let mut result = -1;
		let status = unsafe { velnosub_abi_macro_continue(form.token, button as c_int, &mut result) };
		self.macro_step(&form.name, form.token, status, result);
	}

	fn form_icerik(&mut self, ui: &mut egui::Ui, mobil: bool) {
		// P4.5 III: dialog form şeridi — sınıflara göre egui widget eşlemesi;
		// düğme bölümü alan ödünç alanı bırakıldıktan sonra gelir
		let dug = match self.dialog.as_mut() {
			None => None,
			Some(fd) => {
				ui.add_space(4.0);
				ui.label(
					RichText::new(format!("Makro formu: {} alan, {} düğme",
						fd.alanlar.len(), fd.dugmeler.len()))
					.strong(),
				);
				Self::dialog_fields(ui, fd);
				Some(fd.dugmeler.clone())
			}
		};
		let Some(dug) = dug else { return };
		ui.add_space(6.0);
		if !mobil {
			ui.horizontal(|kut| {
				for (bi, ad) in dug.iter().enumerate() {
					if kut.button(RichText::new(ad).strong()).clicked() {
						self.form_gonder(bi, ad);
					}
				}
			});
		} else {
			// mobil: her düğme dolu genişlik ve 44pt yükseklik
			let gen = ui.available_width();
			for (bi, ad) in dug.iter().enumerate() {
				if ui.add(
					egui::Button::new(RichText::new(ad).strong())
						.min_size(egui::vec2(gen, 44.0)),
				).clicked() {
					self.form_gonder(bi, ad);
				}
			}
		}
		ui.add_space(4.0);
	}

	fn durum_icerik(&mut self, ui: &mut egui::Ui, mobil: bool) {
		// P5.5: kendi dosyalarını açma — iki yüzeyde de erişilir dokunuşlar
		ui.horizontal(|uh| {
			let boy = if mobil { 15.0 } else { 13.0 };
			if uh.button("Komutlar").clicked() {
				self.command_query = Some(String::new());
			}
			if uh.button(RichText::new("Yeni altyazı").size(boy)).clicked() {
				self.request_new_document();
			}
			if uh.button(RichText::new("Altyazı aç…").size(boy)).clicked() {
				self.tarayici_ac(SecimTur::Altyazi);
			}
			if uh.button(RichText::new("Video aç…").size(boy)).clicked() {
				self.tarayici_ac(SecimTur::Video);
			}
			if uh.button(RichText::new("Ses aç…").size(boy)).clicked() {
				self.tarayici_ac(SecimTur::Ses);
			}
		});
		if mobil {
			ui.add_space(4.0);
		} else {
			ui.add_space(2.0);
		}
		if !mobil {
			ui.add_space(6.0);
			ui.horizontal(|ui| {
				if ui.button("Kaydet").clicked() { self.kaydet(); }
				if ui.button("Farklı kaydet").clicked() { self.kayit_yeri_sec(); }
				if ui.button("Yeniden aç").clicked() {
					if let Some(p) = self.path.clone() {
						if let Err(e) = self.belge_ac(&p) {
							self.note = format!("açılamadı: {e}");
						}
					}
				}
				// denetim 4: erişim her iki düzende gerçek eylem — masaüstünde
				// Ayarlar düğmesi, mobilde Ayarlar sekmesi
				if ui.button("Ayarlar").clicked() {
					self.tercihleri_ac();
				}
				let not = durum_notu(ui, "ayarlar-sekmesi", &self.note, true);
				ui.label(not);
			});
			ui.add_space(6.0);
		} else {
			#[cfg(target_os = "android")]
			if ui.button("SRT dışa aktar…")
				.on_hover_text("ASS stilleri ve özel etiketler SRT’ye aktarılmaz").clicked() {
				self.kayit_bicimi("srt", true);
			}
			// mobil: Kaydet/Yeniden aç en az 44pt, not tüm genişlikte
			ui.add_space(8.0);
			let gen = ui.available_width();
			if ui.add(
				egui::Button::new(RichText::new("Kaydet").strong())
					.min_size(egui::vec2(gen, 44.0)),
			).clicked() {
				self.kaydet();
			}
			ui.add_space(8.0);
			if ui.add(
				egui::Button::new("Yeniden aç")
					.min_size(egui::vec2(gen, 44.0)),
			).clicked() {
				if let Some(p) = self.path.clone() {
					if let Err(e) = self.belge_ac(&p) {
						self.note = format!("açılamadı: {e}");
					}
				}
			}
			ui.add_space(6.0);
			if !self.note.is_empty() {
				let not = durum_notu(ui, "mobil-kaydet", &self.note, true);
				ui.label(not);
			}
			ui.add_space(6.0);
		}
	}
}

/// Pending row edits committed together through the document's undo history.
enum Yazi {
	Metin(usize),
	Yorum(usize, bool),
	BasVal(usize, i64),
	SonVal(usize, i64),
	MetinVal(usize, String),
	StilVal(usize, String),
	OyuncuVal(usize, String),
	EtkiVal(usize, String),
	// P8.2: katman (Aegisub Layer alanı; meta_set üzerinden)
	KatmanVal(usize, i32),
	Kenarlar(usize, [i32; 3]),
}

impl GridApp {
	/// P5.4 gece: ABI yazım hattı — önce koalemalı anlık (undo), sonra
	/// çekirdek yazısı; zaman yazımsında ASS kanonizasyonu da burada.
	/// Grid ve edit-kutusu ortak boru.
	fn yazlari_uygula(&mut self, yazi: Vec<Yazi>) {
		if yazi.is_empty() {
			return;
		}
		let metin_satiri = match yazi.as_slice() {
			[Yazi::Metin(i) | Yazi::MetinVal(i, _)] => Some(*i),
			_ => None,
		};
		if !self.an_tut(metin_satiri) {
			self.yerles();
			return;
		}
		self.oniz.eskidi = Some(std::time::Instant::now());
		for y in yazi {
			let Some(h) = self.handle else { break };
			let hata: Result<(), String> = match y {
				Yazi::Metin(i) => {
					let t = self.rows.get(i).map(|r| r.text.clone()).unwrap_or_default();
					edit_line(h, i, &t)
				}
				Yazi::MetinVal(i, ref t) => {
					if let Some(r) = self.rows.get_mut(i) {
						r.text = t.clone();
					}
					edit_line(h, i, t)
				}
				Yazi::BasVal(i, mb) => {
					let sn = self
						.rows
						.get(i)
						.and_then(|r| ass_ms(&r.son).ok())
						.unwrap_or(0);
					if let Some(r) = self.rows.get_mut(i) {
						r.bas = ms_ass(mb);
						r.son = ms_ass(sn);
					}
					times_set(h, i, mb, sn)
				}
				Yazi::SonVal(i, ms) => {
					let mb = self
						.rows
						.get(i)
						.and_then(|r| ass_ms(&r.bas).ok())
						.unwrap_or(0);
					if let Some(r) = self.rows.get_mut(i) {
						r.bas = ms_ass(mb);
						r.son = ms_ass(ms);
					}
					times_set(h, i, mb, ms)
				}
				Yazi::StilVal(i, ref s) => {
					if let Some(r) = self.rows.get_mut(i) {
						r.stil = s.clone();
					}
					meta_set(h, i, Some(s), None, None, None, None)
				}
				Yazi::OyuncuVal(i, ref s) => {
					if let Some(r) = self.rows.get_mut(i) {
						r.oyuncu = s.clone();
					}
					meta_set(h, i, None, Some(s), None, None, None)
				}
				Yazi::EtkiVal(i, ref s) => {
					if let Some(r) = self.rows.get_mut(i) {
						r.etki = s.clone();
					}
					meta_set(h, i, None, None, Some(s), None, None)
				}
				Yazi::Yorum(i, v) => {
					meta_set(h, i, None, None, None, Some(v), None)
				}
				Yazi::Kenarlar(i, margins) => {
					let [left, right, vertical] = margins;
					let result = unsafe {
						velnosub_abi_line_margins(h, i as c_int, left, right, vertical)
					};
					if result == 0 {
						if let Some(row) = self.rows.get_mut(i) {
							row.kenarlar = margins;
						}
						Ok(())
					} else {
						Err(last_error())
					}
				}
				Yazi::KatmanVal(i, v) => {
					if let Some(r) = self.rows.get_mut(i) {
						r.katman = v;
					}
					meta_set(h, i, None, None, None, None, Some(v))
				}
			};
			if let Err(e) = hata {
				self.yerles();
				self.note = format!("işleme hatası: {e}");
				break;
			}
		}
	}

	/// Elle açılan düzen seçim ekranı. Seçim dosyaya yazılır; dosyaya
	/// yazılamazsa oturum seçilmiş düzenle devam eder ve uyarı dürüstçe
	/// gösterilir.
	fn secim_ekrani(&mut self, ui: &mut egui::Ui) {
		ui.add_space(24.0);
		ui.vertical_centered(|ui| {
			ui.label(RichText::new("velnosub").size(30.0).strong());
			ui.add_space(4.0);
			ui.label(RichText::new("Arayüz düzeni").weak());
			ui.add_space(10.0);
			ui.label("Hangi düzeni kullanmak istersin?");
			ui.label(
				RichText::new("Ayarlar bölümünden sonra da değiştirebilirsin.")
					.weak(),
			);
			ui.add_space(20.0);
		});
		let gen = ui.available_width().min(360.0);
		if ui.add(
			egui::Button::new(
				RichText::new("Mobil UI").size(18.0),
			)
			.min_size(egui::vec2(gen, 96.0)),
		).clicked() {
			self.duzen_sec(Duzen::Mobil);
		}
		ui.label(
			RichText::new("Alt sekme çubuğu ve geniş dokunma alanları; küçük ekranda tek elle kullanım için.").weak(),
		);
		ui.add_space(10.0);
		if ui.add(
			egui::Button::new(
				RichText::new("Masaüstü UI").size(18.0),
			)
			.min_size(egui::vec2(gen, 96.0)),
		).clicked() {
			self.duzen_sec(Duzen::Masaustu);
		}
		ui.label(
			RichText::new("Şeritler üst üste; satır başına iki sütunlu mevcut düzen.").weak(),
		);
		ui.add_space(16.0);
		if self.note.starts_with("ayar yazılamadı") {
			ui.label(
				RichText::new(&self.note)
					.color(egui::Color32::from_rgb(220, 120, 90)),
			);
		}
		ui.label(
			RichText::new(format!("ayar dosyası: {}", ayar_yolu())).weak(),
		);
	}

	fn duzen_sec(&mut self, duzen: Duzen) {
		if duzen == Duzen::Secim { return; }
		self.duzen = duzen;
		self.save_appearance();
		self.aktif = Sekme::Altyazi;
	}

	/// Discord Rich Presence'ı ayara ve açık belgeye göre başlatır, günceller
	/// ya da kapatır. Ağır iş ayrı iş parçacığında; burada yalnız karşılaştırma var.
	fn presence_guncelle(&mut self) {
		if !self.discord {
			self.presence = None; // Drop: durumu Discord'dan temizler
			self.presence_denendi = false;
			return;
		}
		if self.presence.is_none() && !self.presence_denendi {
			self.presence_denendi = true;
			self.presence = Presence::baslat();
		}
		let dosya = if !self.discord_dosya {
			Dosya::Gizli
		} else {
			match self.path.as_deref().and_then(|yol| std::path::Path::new(yol).file_name()).and_then(|ad| ad.to_str()) {
				Some(ad) => Dosya::Ad(ad.to_owned()),
				None => Dosya::Yeni,
			}
		};
		if let Some(presence) = self.presence.as_mut() {
			presence.guncelle(presence::Durum { dosya });
		}
	}

	fn save_appearance(&mut self) {
		let kayit = match self.duzen {
			Duzen::Otomatik => "otomatik",
			Duzen::Mobil => "mobil",
			Duzen::Masaustu => "masaustu",
			Duzen::Fluent => "fluent",
			Duzen::Secim => "mobil",
		};
		let tema_kel = match self.preferred_theme {
			Some(Tema::Koyu) => "koyu",
			Some(Tema::Acik) => "acik",
			None => "sistem",
		};
		match write_appearance(
			kayit, tema_kel, self.system_colors, self.high_contrast,
			self.discord, self.discord_dosya,
		) {
			Ok(()) => self.note = String::new(),
			Err(e) => {
				self.note =
					format!("ayar yazılamadı ({}): {e}", ayar_yolu());
			}
		}
	}

	fn refresh_appearance(&mut self, ctx: &egui::Context) {
		let system = system_appearance();
		let system_light = system[0] == 1 || (system[0] == 0 && ctx.system_theme() == Some(egui::Theme::Light));
		let theme = self.preferred_theme.unwrap_or(if system_light { Tema::Acik } else { Tema::Koyu });
		let dark = theme == Tema::Koyu;
		let (mut accent, mut surface) = if dark { (0xcab4ff, 0x201c29) } else { (0x6744a5, 0xfaf6ff) };
		if self.system_colors && system[1] != 0 {
			accent = system[if dark { 2 } else { 1 }];
			surface = system[if dark { 4 } else { 3 }];
		}
		let key = (theme, accent, surface, self.high_contrast);
		if self.appearance_key == Some(key) { return; }
		self.appearance_key = Some(key);
		ctx.all_styles_mut(|style| apply_material_colors(style, key));
	}

	/// Ayarlar bölümü: düzen seçimi canlı etkilidir ve hep dosyaya yazılır;
	/// ayrıca ilk seçim ekranına dönüş gerçek bir eylemdir.
	fn ayarlar_bolum(&mut self, ui: &mut egui::Ui) {
		egui::ScrollArea::vertical()
			.id_salt("mobil-ayarlar")
			.show(ui, |ui| {
				ui.add_space(8.0);
				ui.heading("Ayarlar");
				if ui.add(egui::Button::new("Tüm tercihler…").min_size(egui::vec2(0.0, 44.0))).clicked() { self.tercihleri_ac(); }
				self.ayarlar_icerik(ui);
			});
	}

	/// Ayarlar içeriği: mobil Ayarlar sekmesinde ve masaüstündeki Ayarlar
	/// penceresinde AYNI gövde kullanılır.
	fn ayarlar_icerik(&mut self, ui: &mut egui::Ui) {
		ui.add_space(8.0);
		ui.label(RichText::new("Arayüz düzeni").strong());
		ui.add_space(4.0);
		let gen = ui.available_width().min(360.0);
		for (duzen, etiket) in DUZENLER {
			if ui.add(
				egui::Button::new(RichText::new(etiket).size(18.0))
					.min_size(egui::vec2(gen, 44.0))
					.selected(self.duzen == duzen),
			).clicked() {
				self.duzen_sec(duzen);
				return;
			}
		}
		ui.label(
			RichText::new(match self.duzen {
				Duzen::Otomatik => "seçili: otomatik (yatayda Aegisub, dikeyde mobil)",
				Duzen::Mobil => "seçili: mobil UI",
				Duzen::Masaustu => "seçili: klasik masaüstü",
				Duzen::Fluent => "seçili: Fluent masaüstü",
				Duzen::Secim => "seçili: ilk seçim ekranı",
			})
			.weak(),
		);
		// denetim 7: açık tema seceneği — seçim anında uygulanır ve
		// dosyaya kalıcı yazılır
		ui.add_space(12.0);
		ui.label(RichText::new("Tema").strong());
		ui.add_space(4.0);
		let mut changed = false;
		ui.horizontal_wrapped(|ui| {
			for (mode, label) in [(None, "Sistemi izle"), (Some(Tema::Acik), "Açık"), (Some(Tema::Koyu), "Koyu")] {
				changed |= ui.selectable_value(&mut self.preferred_theme, mode, label).changed();
			}
		});
		if cfg!(target_os = "android") {
			changed |= ui.add_enabled(system_appearance()[1] != 0,
				egui::Checkbox::new(&mut self.system_colors, "Duvar kâğıdı renklerini kullan")).changed();
		}
		changed |= ui.checkbox(&mut self.high_contrast, "Kontrastı artır").changed();
		#[cfg(not(target_os = "android"))]
		{
			ui.add_space(12.0);
			ui.label(RichText::new("Discord").strong());
			ui.add_space(4.0);
			changed |= ui.checkbox(&mut self.discord, "Discord durumunda göster").changed();
			changed |= ui
				.add_enabled(self.discord, egui::Checkbox::new(&mut self.discord_dosya, "Dosya adını da göster"))
				.changed();
			if presence::kimlik().is_none() {
				ui.label(RichText::new("Discord uygulama kimliği tanımlı değil; durum henüz paylaşılmıyor.").weak());
			}
		}
		if changed {
			self.save_appearance();
			self.refresh_appearance(ui.ctx());
			ui.ctx().request_repaint();
		}
		if ui.add(egui::Button::new("Klavye kısayolları…")
			.min_size(egui::vec2(gen, 44.0))).clicked() {
			self.hotkeys_window = true;
		}
		ui.add_space(12.0);
		if ui.add(
			egui::Button::new("İlk seçim ekranını tekrar göster")
				.min_size(egui::vec2(gen, 44.0)),
		).clicked() {
			self.duzen = Duzen::Secim;
		}
		ui.add_space(12.0);
		if self.note.starts_with("ayar yazılamadı") {
			ui.label(
				RichText::new(&self.note)
					.color(egui::Color32::from_rgb(220, 120, 90)),
			);
		}
	}

	fn hotkey_dialog(&mut self, ctx: &egui::Context) {
		if !self.hotkeys_window { return; }
		let mut open = true;
		if let Some(action) = self.hotkey_capture {
			let pressed = ctx.input_mut(|input| {
				let index = input.events.iter().position(|event| matches!(event,
					egui::Event::Key { pressed: true, repeat: false, .. }))?;
				Some(input.events.remove(index))
			});
			if let Some(egui::Event::Key { key, modifiers, .. }) = pressed {
				use egui::Key::*;
				match key {
					Escape => self.hotkey_capture = None,
					ShiftLeft | ShiftRight | ControlLeft | ControlRight | AltLeft | AltRight |
						SuperLeft | SuperRight => {}
					_ => {
						let modifiers = crate::hotkeys::normal_modifiers(modifiers);
						let shortcut = egui::KeyboardShortcut::new(modifiers, key);
						match self.hotkeys.set(action, shortcut) {
							Ok(()) => {
								self.hotkey_capture = None;
								self.note = self.hotkeys.save(&hotkeys_path()).err().map_or_else(
									|| "Kısayol kaydedildi".into(), |error| format!("Kısayol kaydedilemedi: {error}"));
							}
							Err(conflict) => self.note = format!("Bu kısayol {conflict} komutuna atanmış"),
						}
					}
				}
			}
		}
		pencereler::pencere(ctx, "Klavye kısayolları", &mut open).vscroll(true).show(ctx, |ui| {
			ui.add(TextEdit::singleline(&mut self.ek.kisayol_ara).hint_text("Komut ya da tuş ara"));
			let terim = crate::islemler::ara_sade(&self.ek.kisayol_ara);
			let mut kaldir = None;
			ScrollArea::vertical().max_height(360.0).show(ui, |ui| for (action, id, label, _) in crate::hotkeys::tumu() {
				let keys = self.hotkeys.shortcuts(action).iter()
					.map(|key| ctx.format_shortcut(key)).collect::<Vec<_>>().join(" / ");
				if ![label, &keys].iter().any(|metin| crate::islemler::ara_sade(metin).contains(&terim)) { continue; }
				ui.push_id(id, |ui| ui.horizontal_wrapped(|ui| {
					ui.label(label);
					let button = if self.hotkey_capture == Some(action) { "Tuşlara bas…" }
						else if keys.is_empty() { "Ata" } else { &keys };
					if ui.button(button).clicked() { self.hotkey_capture = Some(action); }
					if !keys.is_empty() && ui.small_button(ikon::CLOSE).on_hover_text("Kısayolu kaldır").clicked() { kaldir = Some(action); }
				}));
			});
			if let Some(action) = kaldir {
				self.hotkeys.kaldir(action);
				self.note = self.hotkeys.save(&hotkeys_path()).err().map_or_else(
					|| "Kısayol kaldırıldı".into(), |error| format!("Kısayol kaydedilemedi: {error}"));
			}
			if ui.button("Varsayılana dön").clicked() {
				self.hotkey_capture = None;
				self.hotkeys.reset();
				self.note = self.hotkeys.save(&hotkeys_path()).err().map_or_else(
					|| "Varsayılan kısayollar geri yüklendi".into(), |error| format!("Kısayol kaydedilemedi: {error}"));
			}
			ui.label(&self.note);
		});
		self.hotkeys_window = open;
		if !open { self.hotkey_capture = None; }
	}

	fn mobil_cerceve(&mut self, ui: &mut egui::Ui) {
		self.ek.masaustu = false;
		let sekmeler = [
			(Sekme::Altyazi, ikon::SUBTITLES, "Düzenle"),
			(Sekme::Zamanlama, ikon::AUDIO, "Zamanla"),
			(Sekme::Dizgi, ikon::PALETTE, "Dizgi"),
			(Sekme::Ayarlar, ikon::SETTINGS, "Ayarlar"),
		];
		Panel::top("mobile-actions").show(ui, |ui| {
			ui.horizontal(|ui| {
				ui.spacing_mut().interact_size.y = 44.0;
				ui.menu_button("Dosya", |menu| {
					if menu.button("Yeni altyazı").clicked() {
						self.request_new_document();
						menu.close();
					}
					if menu.button("Altyazı aç…").clicked() {
						self.tarayici_ac(SecimTur::Altyazi);
						menu.close();
					}
					if menu.button("Farklı kaydet…").clicked() {
						self.kayit_yeri_sec();
						menu.close();
					}
					#[cfg(target_os = "android")]
					if menu.button("SRT dışa aktar…").clicked() {
						self.kayit_bicimi("srt", true);
						menu.close();
					}
				});
				let mut video_button = egui::Button::new("Video aç…");
				if self.video.is_none() {
					let selection = ui.visuals().selection;
					video_button = egui::Button::new(RichText::new("Video aç…").color(selection.stroke.color))
						.fill(selection.bg_fill);
				}
				if ui.add(video_button).clicked() {
					self.tarayici_ac(SecimTur::Video);
				}
				if ui.button("Kaydet").clicked() {
					self.kaydet();
				}
				ui.menu_button("⋯", |menu| {
					if menu.button("Komutlar…").clicked() {
						self.command_query = Some(String::new());
						menu.close();
					}
					if menu.button("Otomasyon…").clicked() {
						self.lua_window = true;
						menu.close();
					}
					if menu.button("Geri al").clicked() {
						self.geri_al();
						menu.close();
					}
					if menu.button("İleri al").clicked() {
						self.ileri_al();
						menu.close();
					}
				}).response.on_hover_text("Düzenleme komutları");
			});
		});
		Panel::bottom("vtabs").show(ui, |ui| {
			if !self.note.is_empty() {
				ui.add(egui::Label::new(RichText::new(&self.note).weak()).truncate())
					.on_hover_text(&self.note);
			}
			ui.horizontal(|ui| {
				ui.spacing_mut().item_spacing.x = 4.0;
				ui.spacing_mut().button_padding = egui::vec2(2.0, 4.0);
				let width = ((ui.available_width() - 12.0) / 4.0).floor();
				for (tab, icon, label) in sekmeler {
					let secili = self.aktif == tab;
					let yanit = ui.add(egui::Button::selectable(secili, "").min_size(egui::vec2(width, 52.0)));
					yanit.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, secili, label));
					// İki satır ayrı çizilir; tek metin sola yaslanıp simgeyi kaydırıyordu.
					let renk = ui.style().interact_selectable(&yanit, secili).text_color();
					for (metin, boy, dy) in [(icon, 20.0, -10.0), (label, 13.0, 12.0)] {
						ui.painter().text(yanit.rect.center() + egui::vec2(0.0, dy), egui::Align2::CENTER_CENTER,
							metin, egui::FontId::proportional(boy), renk);
					}
					if yanit.clicked() && !secili {
						self.stop_timeline_playback();
						self.aktif = tab;
					}
				}
			});
		});
		CentralPanel::default().show(ui, |ui| match self.aktif {
			Sekme::Altyazi => {
				if self.video.is_some() {
					self.video_icerik(ui, true, true);
					ui.separator();
				}
				ui.horizontal_wrapped(|ui| {
					ui.spacing_mut().interact_size.y = 44.0;
					if ui.add_enabled(!self.rows.is_empty(), egui::Button::new("Çeviri asistanı")).clicked() {
						self.open_translation();
					}
					if ui.button("Satır ekle").clicked() { self.satir_ekle_tetik(false); }
				});
				if self.secili.is_some() {
					let max_height = (ui.available_height() * 0.48).max(0.0);
					ScrollArea::vertical().id_salt("mobile-row-editor").max_height(max_height)
						.show(ui, |ui| self.duzen_kutusu(ui, true));
					ui.separator();
				}
				self.grid_icerik(ui, true);
			}
			Sekme::Zamanlama => {
				ScrollArea::vertical().id_salt("mobile-timing").show(ui, |ui| {
					ui.horizontal_wrapped(|ui| {
						ui.spacing_mut().interact_size.y = 44.0;
						if ui.button("Ses aç…").clicked() { self.tarayici_ac(SecimTur::Ses); }
						if ui.button("Zaman kaydır…").clicked() { self.shift_win = true; }
						if ui.button("Karaoke…").clicked() { self.open_karaoke_dialog(); }
						if ui.button("Zamanlamayı düzelt…").clicked() { self.open_timing_processor(); }
					});
					self.ses_icerik(ui, true);
				});
			}
			Sekme::Dizgi => {
				ui.horizontal_wrapped(|ui| {
					ui.spacing_mut().interact_size.y = 44.0;
					if ui.button("Stil yöneticisi…").clicked() { self.stil_win = true; }
					if ui.button("Yazı tipi toplayıcı…").clicked() { self.open_font_collector(); }
				});
				if self.video.is_some() {
					ScrollArea::vertical().id_salt("mobile-typeset").show(ui, |ui| {
						self.video_icerik(ui, true, false);
					});
				}
			}
			Sekme::Ayarlar => {
				ScrollArea::vertical().id_salt("mobile-settings").show(ui, |ui| {
					self.ayarlar_bolum(ui);
					if self.dialog.is_some() { self.form_icerik(ui, true); }
				});
			}
		});
		self.diyaloglar(ui);
	}

	/// Video/ses dosyası yükler ve notu tazeler (menü/toolbar çağrısı)
	fn video_ac(&mut self, path: &str) {
		self.stop_timeline_playback();
		let input = path.to_owned();
		let (send, result) = std::sync::mpsc::channel();
		let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
		let worker_cancel = cancel.clone();
		// Önceki açılıştan kalan ilerleme (%100) yeni pencerede görünmesin.
		unsafe { velnosub_abi_video_progress(1) };
		match std::thread::Builder::new().name("velnosub-video".into()).spawn(move || {
			let result = CString::new(input.as_str()).map_err(|error| error.to_string()).and_then(|path| {
				let h = unsafe {
					velnosub_ui_open_video(path.as_ptr(), audio_cancelled,
						std::sync::Arc::as_ptr(&worker_cancel).cast())
				};
				let opened = OpenedVideo(Some(document_io_result(h, "Video dosyası açılamadı")?));
				let (width, height, _, _) = video_geom(h)?;
				let pixels = video_kare(h, 0, width, height)?;
				Ok(ReadyVideo { opened, path: input, first_frame: bgra_to_image(&pixels, width, height) })
			});
			let _ = send.send(result);
		}) {
			Ok(_) => {
				self.pending_video = Some(PendingVideo { cancel, result });
				self.note = "Video kareleri dizinleniyor…".into();
			}
			Err(error) => self.note = format!("Video yükleyicisi başlatılamadı: {error}"),
		}
	}

	fn video_yukleme_sonucu(&mut self, ctx: &egui::Context) {
		let Some(pending) = &self.pending_video else { return };
		match pending.result.try_recv() {
			Ok(result) => {
				self.pending_video = None;
				if let Err(error) = result.and_then(|ready| self.load_video(ctx, ready)) {
					self.note = format!("Video açılamadı: {error}");
				}
			}
			Err(std::sync::mpsc::TryRecvError::Disconnected) => {
				self.pending_video = None;
				self.note = "Video yükleyicisi kapandı".into();
			}
			Err(std::sync::mpsc::TryRecvError::Empty) => (),
		}
	}

	fn video_file_transfer_pending(&self) -> bool {
		#[cfg(target_os = "android")]
		return matches!(self.android_belge, Some(AndroidBelge::Ac(SecimTur::Video)));
		#[cfg(not(target_os = "android"))]
		false
	}

	fn video_loading_window(&mut self, ctx: &egui::Context) {
		if self.video_file_transfer_pending() {
			video_loading_dialog(ctx, "Video dosyası alınıyor…", false);
			return;
		}
		if self.pending_video.is_some() {
			// Dizinleyici ilerlemeyi binde olarak bildirir; bilinmiyorsa -1 ve
			// gösterge belirsiz kipte kalır.
			let binde = unsafe { velnosub_abi_video_progress(0) };
			let ilerleme = (binde >= 0).then(|| binde as f32 / 1000.0);
			let destek = match ilerleme {
				Some(oran) => format!("Kareler dizinleniyor · %{}", (oran * 100.0).round() as u32),
				None => "Kareler dizinleniyor".to_owned(),
			};
			if video_loading_dialog_progress(ctx, "Video hazırlanıyor", Some(&destek), ilerleme, true) {
				self.cancel_video_open();
			}
		}
	}

	fn cancel_video_open(&mut self) {
		self.pending_video = None;
		self.note = "Video yükleme iptal edildi".into();
	}

	fn ses_ac(&mut self, yol: &str) {
		self.ek.ses_sessiz = false;
		let (send, result) = std::sync::mpsc::channel();
		let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
		let worker_cancel = cancel.clone();
		let yol = yol.to_owned();
		match std::thread::Builder::new().name("velnosub-audio".into()).spawn(move || {
			let _ = send.send(Self::audio_open(&yol, &worker_cancel).map(|opened| (opened, yol)));
		}) {
			Ok(_) => {
				self.pending_audio = Some(PendingAudio { cancel, result });
				self.note = "ses yükleniyor…".into();
			}
			Err(e) => self.note = format!("ses yükleyicisi başlatılamadı: {e}"),
		}
	}

	fn ses_yukleme_sonucu(&mut self, ui: &mut egui::Ui) {
		let Some(pending) = &self.pending_audio else { return };
		match pending.result.try_recv() {
			Ok(result) => {
				self.pending_audio = None;
				if let Err(e) = result.and_then(|(opened, path)| self.load_audio(opened, path)) {
					// Video açılınca kendiliğinden denenen ses: sessiz video hata değildir.
					self.note = if self.ek.ses_sessiz { "Video açıldı; ses akışı yok".into() } else { format!("ses açılamadı: {e}") };
				}
			}
			Err(std::sync::mpsc::TryRecvError::Disconnected) => {
				self.pending_audio = None;
				self.note = "ses yükleyicisi kapandı".into();
			}
			Err(std::sync::mpsc::TryRecvError::Empty) => {
				ui.horizontal(|ui| {
					ui.spinner();
					ui.label("Ses yükleniyor…");
					if ui.button("İptal").clicked() {
						self.pending_audio = None;
						self.note = "ses yükleme iptal edildi".into();
					}
				});
				ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
			}
		}
	}

	/// P7.1: aegisub player mantığı — "aktif satırı oynat": pencere =
	/// seçili satırın (baş, son) ms'i; seçili yoksa tüm ses süresi.
	/// Dönüş: (baş_ms, son_ms, rate, toplam_örnek)
	fn oynat_penceresi(&self) -> (i64, i64, i64, i64) {
		let rate = self.audio.as_ref().map(|a| a.rate as i64).unwrap_or(0);
		let toplam = self.audio.as_ref().map(|a| a.toplam).unwrap_or(0);
		let (bas, son) = self
			.secili
			.and_then(|i| self.rows.get(i))
			.map(|r| (ass_ms(&r.bas).unwrap_or(0), ass_ms(&r.son).unwrap_or(0)))
			.filter(|(b, s)| s > b)
			.unwrap_or((0, if rate > 0 { toplam * 1000 / rate } else { 0 }));
		(bas, son, rate, toplam)
	}

	/// Menü çubuğu: komutlar `komutlar::KOMUTLAR` tablosundan gelir, yalnız
	/// duruma bağlı alt menüler burada eklenir.
	fn menu_cubugu(&mut self, ui: &mut egui::Ui) {
		egui::MenuBar::new().ui(ui, |mb| {
			mb.menu_button("Dosya", |m| {
				self.menu_ciz(m, "Dosya");
				m.separator();
				self.son_kullanilan_menusu(m, "altyazi");
				m.menu_button(format!("Altyazı açma kodlaması: {}", self.subtitle_encoding), |menu| {
					for encoding in ["UTF-8", "UTF-16LE", "UTF-16BE", "Windows-1252", "Windows-1254",
						"Windows-1251", "ISO-8859-9", "Shift_JIS", "GB18030", "Big5", "EUC-KR", "KOI8-R"] {
						if menu.selectable_value(&mut self.subtitle_encoding, encoding, encoding).clicked() {
							menu.close();
						}
					}
				});
				#[cfg(target_os = "android")]
				if m.button("SRT dışa aktar…").clicked() {
					self.kayit_bicimi("srt", true);
					m.close();
				}
			});
			for menu in ["Düzenle", "Altyazı", "Zamanlama"] {
				mb.menu_button(menu, |m| self.menu_ciz(m, menu));
			}
			mb.menu_button("Video", |m| {
				self.menu_ciz(m, "Video");
				m.separator();
				self.son_kullanilan_menusu(m, "video");
				if self.video.is_some() {
					self.son_kullanilan_menusu(m, "timecode");
					self.son_kullanilan_menusu(m, "anakare");
				}
			});
			mb.menu_button("Ses", |m| {
				self.menu_ciz(m, "Ses");
				m.separator();
				self.son_kullanilan_menusu(m, "ses");
			});
			mb.menu_button("Otomasyon", |m| {
				self.menu_ciz(m, "Otomasyon");
				m.separator();
				if m.button("Ana harf").clicked() {
					self.makro_uygula();
					m.close();
				}
				self.makro_menusu(m);
			});
			mb.menu_button("Görünüm", |m| {
				m.menu_button("Arayüz düzeni", |m| for (duzen, etiket) in DUZENLER {
					if m.selectable_label(self.duzen == duzen, etiket).clicked() {
						self.duzen_sec(duzen);
						m.close();
					}
				});
				m.horizontal(|m| {
					if m.button("−").clicked() { self.zoom = (self.zoom - 0.1).max(0.6); }
					if m.button(format!("{:.1}×", self.zoom)).clicked() { self.zoom = 1.0; }
					if m.button("+").clicked() { self.zoom = (self.zoom + 0.1).min(1.6); }
				});
				m.separator();
				self.menu_ciz(m, "Görünüm");
			});
			mb.menu_button("Yardım", |m| self.menu_ciz(m, "Yardım"));
		});
	}

	/// Edit the selected row's text, timing, and ASS metadata.
	fn duzen_kutusu(&mut self, ui: &mut egui::Ui, mobil: bool) {
		let Some(i) = self.secili else {
			ui.label(RichText::new("satır seç (grid'e dokun)").weak());
			return;
		};
		let Some(sat) = self.rows.get(i) else {
			return;
		};
		let fluent = self.duzen == Duzen::Fluent;
		if fluent {
			ui.label(RichText::new("Kaynak").strong().color(ui.visuals().text_color()));
			let source = self.source_rows.get(&sat.id).map(String::as_str).unwrap_or("—");
			ScrollArea::vertical().id_salt("fluent-source").max_height(54.0).show(ui, |ui| {
				ui.label(source);
			});
		}
		let mut metin = sat.text.clone();
		let mut bas = sat.bas.clone();
		let mut son = sat.son.clone();
		let stil = sat.stil.clone();
		let mut oyuncu = sat.oyuncu.clone();
		let mut etki = sat.etki.clone();
		let yorum_sabit = sat.yorum;
		let mut yorum = yorum_sabit;
		let mut katman = sat.katman;
		let mut kenarlar = sat.kenarlar;
		let stil_kata: Vec<String> =
			self.stiller.iter().map(|s| s.name.clone()).collect();
		let mut yazi: Vec<Yazi> = Vec::new();
		let mut hatalar: Vec<String> = Vec::new();
		let hedef = if mobil { 44.0 } else { 0.0 };
		let mut komut: Option<&'static str> = None;
		let kenarlar_sabit = sat.kenarlar;
		let (bas_sabit, son_sabit) = (sat.bas.clone(), sat.son.clone());
		self.sozlugu_yukle();
		ui.vertical(|ev| {
			let touch_editor = mobil.then(|| {
				ev.label(RichText::new("Altyazı metni").strong().color(ev.visuals().text_color()));
				let genislik = ev.available_width();
				// Dokunmatik klavyede Enter satır sonudur; masaüstündeki gibi sonraki satıra geçmez.
				ev.scope(|ev| {
					let renk = ev.visuals().widgets.inactive.text_color();
					ev.visuals_mut().override_text_color = Some(renk);
					metin_duzenle(ev, &mut metin, i, self.dictionary.as_ref(), |kutu| kutu.desired_width(genislik).desired_rows(2)
						.return_key(egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Enter)))
				}).inner
			});
			ev.horizontal_wrapped(|h| {
				// Yorum onaykutusu — aegisub edit kutusu başlığı; mobilde
				// dar onaykutusu darlana (kutu mesafesi dilimi)
				if h.checkbox(&mut yorum, "Yorum").changed() && yorum != yorum_sabit {
					yazi.push(Yazi::Yorum(i, yorum));
				}
				// Preserve layers already stored in the ASS file.
				h.label(RichText::new("Katman").weak());
				if h
					.add(
						egui::DragValue::new(&mut katman)
							.range(0..=i32::MAX)
							.clamp_existing_to_range(false)
							.speed(0.1),
					)
					.changed()
				{
					yazi.push(Yazi::KatmanVal(i, katman));
				}
				let mb = ass_ms(&bas).unwrap_or(0);
				let ms = ass_ms(&son).unwrap_or(0);
				let sure = (ms - mb).max(0);
				let (harf, cps) = Self::karakter_ozeti(&metin, sure);
				if !fluent { h.label(RichText::new(format!("süre {sure} ms")).weak()); }
				h.label(RichText::new(format!("Karakter {harf}")).weak());
				let cps_metni = RichText::new(format!("CPS {cps:.1}"));
				h.label(match Self::cps_rengi(h, cps) { Some(renk) => cps_metni.color(renk), None => cps_metni.weak() });
			});
			ev.horizontal_wrapped(|h| {
				// Stil seçici — çekirdek stilleri; boş stil listesine
				// dokunulmaz (dosyanın kendi stil okuması load_styles)
				let sec_stil = stil.clone();
				egui::ComboBox::from_id_salt(format!("ekstil{i}"))
					.selected_text(&stil)
					.width(if mobil { 140.0 } else { 110.0 })
					.show_ui(h, |c| {
						for ad in &stil_kata {
							if c
								.selectable_label(sec_stil == *ad, ad.clone())
								.clicked()
							{
								yazi.push(Yazi::StilVal(i, ad.clone()));
							}
						}
					});
				// Oyuncu ve efekt satırın kalanını paylaşır.
				if !mobil { grup_sigdir(h, 300.0); }
				let kalan = ((h.available_size_before_wrap().x - 130.0) * 0.5).clamp(60.0, 260.0);
				h.label(RichText::new("Oyuncu").weak());
				let w_oy = if mobil { h.available_width() * 0.5 } else { kalan };
				if TextEdit::singleline(&mut oyuncu)
					.desired_width(w_oy)
					.show(h)
					.response
					.changed()
				{
					let v = oyuncu.clone();
					yazi.push(Yazi::OyuncuVal(i, v));
				}
				h.label(RichText::new("Efekt").weak());
				if TextEdit::singleline(&mut etki)
					.desired_width(if mobil { 88.0 } else { kalan })
					.show(h)
					.response
					.changed()
				{
					yazi.push(Yazi::EtkiVal(i, etki.clone()));
				}
			});
			ev.horizontal_wrapped(|h| {
				h.label(RichText::new("Başlangıç").weak());
				if TextEdit::singleline(&mut bas)
					.desired_width(SAAT_GEN)
					.font(egui::TextStyle::Monospace)
					.show(h)
					.response
					.changed()
				{
					match ass_ms(&bas) {
						Ok(v) => yazi.push(Yazi::BasVal(i, v)),
						Err(e) => hatalar.push(e),
					}
				}
				grup_sigdir(h, SAAT_GEN + 60.0);
				h.label(RichText::new("Bitiş").weak());
				if TextEdit::singleline(&mut son)
					.desired_width(SAAT_GEN)
					.font(egui::TextStyle::Monospace)
					.show(h)
					.response
					.changed()
				{
					match ass_ms(&son) {
						Ok(v) => yazi.push(Yazi::SonVal(i, v)),
						Err(e) => hatalar.push(e),
					}
				}
				if fluent {
					let ms_bas = ass_ms(&bas_sabit).unwrap_or(0);
					let mut sure_metni = ms_ass((ass_ms(&son_sabit).unwrap_or(0) - ms_bas).max(0));
					grup_sigdir(h, SAAT_GEN + 60.0);
					h.label(RichText::new("Süre").weak());
					if TextEdit::singleline(&mut sure_metni)
						.desired_width(SAAT_GEN)
						.font(egui::TextStyle::Monospace)
						.show(h)
						.response
						.changed()
					{
						match ass_ms(&sure_metni) {
							Ok(v) => yazi.push(Yazi::SonVal(i, ms_bas + v)),
							Err(e) => hatalar.push(e),
						}
					}
				}
			});
			// P5.4 gece: metin kutusu ÖNCE — imleci bu çerçeveden alır;
			// tag şeridi ALTA (başparmak kolu: antislop-layoutmobile)
			let out = if let Some(out) = touch_editor {
				out
			} else {
				if fluent { ev.label(RichText::new("Çeviri").strong().color(ev.visuals().text_color())); }
				// P6.2: düzen kutusu SABİT bant — uzun metin iç-alanda kayar
				// (aegisub edit-pane kuralı; pencere kaydırması yok)
				// Fluent'te kutu, altındaki iki satıra yer bırakıp kalan yüksekliği doldurur.
				let satir_yuk = ev.text_style_height(&egui::TextStyle::Body).max(1.0);
				let alt_satirlar = 2.0 * (ev.spacing().interact_size.y + ev.spacing().item_spacing.y) + 8.0;
				let yuk = if fluent { (ev.clip_rect().bottom() - ev.cursor().min.y - alt_satirlar).max(54.0) } else { 80.0 };
				let satirlar = if fluent { (((yuk - 6.0) / satir_yuk).floor() as usize).max(2) } else { 2 };
				egui::ScrollArea::vertical()
					.max_height(yuk)
					.auto_shrink([false, true])
					.show(ev, |se| {
						let genislik = if fluent { se.available_width() } else { se.available_width().min(620.0) };
						metin_duzenle(se, &mut metin, i, self.dictionary.as_ref(), |kutu| kutu.desired_width(genislik).desired_rows(satirlar))
					})
					.inner
			};
			let imlec: usize = out
				.cursor_range
				.map(|cr| cr.primary.index.min(cr.secondary.index).0)
				.unwrap_or(usize::MAX);
			let mut degisti = out.response.changed();
			if !mobil {
				Self::etiket_ipucu(ev, &out, &metin);
				match self.metin_sag_tik(&out.response, &mut metin, i) {
					paneller::MetinIsi::Yok => {}
					paneller::MetinIsi::Degisti => degisti = true,
					paneller::MetinIsi::Komut(kimlik) => komut = Some(kimlik),
				}
			}
			if degisti {
				let v = metin.clone();
				yazi.push(Yazi::MetinVal(i, v));
			}
			// tag şeridi — imleç konumuna ekler; mobilde 44×44 hedef bandı
			// + sarılma (yatay taşma yok: horizontal_wrapped)
			ev.horizontal_wrapped(|h| {
				if !mobil {
					komut = self.bicim_dugmeleri(h, i);
					if let Some(etiket) = Self::etiket_menusu(h) {
						metin.insert_str(crate::islemler::bayt_konumu(&metin, imlec), etiket);
						yazi.push(Yazi::MetinVal(i, metin.clone()));
					}
					return;
				}
				for (ad, tag) in TAGS {
					let deg = if mobil {
						h.add_sized(
							[hedef, hedef],
							egui::Button::new(RichText::new(ad).strong()),
						)
					} else {
						h.button(ad)
					};
					if deg.clicked() {
						let konum = imlec.min(metin.chars().count());
						let bayt = metin
							.char_indices()
							.nth(konum)
							.map(|(b, _)| b)
							.unwrap_or(metin.len());
						let (ilk, geri) = metin.split_at(bayt);
						metin = format!("{ilk}{tag}{geri}");
						yazi.push(Yazi::MetinVal(i, metin.clone()));
					}
				}
			});
			ev.horizontal_wrapped(|row| {
				for (label, margin) in ["Sol", "Sağ", "Dikey"].into_iter().zip(&mut kenarlar) {
					row.label(label);
					row.add(egui::DragValue::new(margin)
						.range(0..=i32::MAX).clamp_existing_to_range(false));
				}
			});
			if kenarlar != kenarlar_sabit {
				yazi.push(Yazi::Kenarlar(i, kenarlar));
			}
		});
		for e in hatalar {
			self.note = format!("saat hatası: {e}");
		}
		self.yazlari_uygula(yazi);
		if let Some(kimlik) = komut { self.komutu_calistir(kimlik, &ui.ctx().clone()); }
	}
}

	// ---------- P5.4 gece: tag'i imleç konumuna ekleme yardımcısı ---------
	// TextEditOutput.cursor_range bize dizge-uzayında CCursor verir (karakter
	// sayısı); bayt sınırına char_indices ile inip split atarız (multi-byte
	// Türkçe metin güvenli).

const TAGS: [(&str, &str); 8] = [
	("B", "{\\b1}"),
	("I", "{\\i1}"),
	("U", "{\\u1}"),
	("S", "{\\s1}"),
	("\\N", "\\N"),
	("an1", "{\\an1}"),
	("an2", "{\\an2}"),
	("an3", "{\\an3}"),
];

impl GridApp {
	/// Aegisub düzenleme paneli (yalnız masaüstü düzeni): üst satırda yorum,
	/// stil, oyuncu ve efekt; ikinci satırda katman, zamanlar, süre, kenar
	/// boşlukları ve etiket düğmeleri; altında tam genişlik metin kutusu.
	/// Mobil ve Fluent düzenleri ortak `duzen_kutusu`'nu kullanmaya devam eder.
	fn aegisub_duzen_kutusu(&mut self, ui: &mut egui::Ui) {
		let Some(i) = self.secili else {
			ui.label(RichText::new("satır seç").weak());
			return;
		};
		let Some(sat) = self.rows.get(i) else { return };
		let mut metin = sat.text.clone();
		let mut bas = sat.bas.clone();
		let mut son = sat.son.clone();
		let stil = sat.stil.clone();
		let mut oyuncu = sat.oyuncu.clone();
		let mut etki = sat.etki.clone();
		let yorum_sabit = sat.yorum;
		let mut yorum = yorum_sabit;
		let mut katman = sat.katman;
		let mut kenarlar = sat.kenarlar;
		let kenarlar_sabit = sat.kenarlar;
		let stil_kata: Vec<String> = self.stiller.iter().map(|s| s.name.clone()).collect();
		let mut yazi: Vec<Yazi> = Vec::new();
		let mut hatalar: Vec<String> = Vec::new();
		let mut stil_penceresi = false;
		let mut komut: Option<&'static str> = None;
		self.sozlugu_yukle();

		let ms_bas = ass_ms(&bas).unwrap_or(0);
		let ms_son = ass_ms(&son).unwrap_or(0);
		let sure = (ms_son - ms_bas).max(0);
		let mut sure_metni = ms_ass(sure);
		let (harf, cps) = Self::karakter_ozeti(&metin, sure);
		// Etiket düğmeleri metin kutusunun üstünde; imleç önceki karenin durumundan okunur.
		let metin_id = komutlar::metin_kimligi(i);
		let imlec: usize = egui::TextEdit::load_state(ui.ctx(), metin_id)
			.and_then(|durum| durum.cursor.char_range())
			.map(|cr| cr.primary.index.min(cr.secondary.index).0)
			.unwrap_or(usize::MAX);

		ui.spacing_mut().item_spacing.y = 4.0;
		// Satır 1: Yorum, stil, Düzenle, oyuncu, efekt, karakter sayısı.
		ui.horizontal(|h| {
			if h.checkbox(&mut yorum, "Yorum").changed() && yorum != yorum_sabit {
				yazi.push(Yazi::Yorum(i, yorum));
			}
			let sec_stil = stil.clone();
			egui::ComboBox::from_id_salt(format!("ekstil{i}"))
				.selected_text(&stil)
				.width(140.0)
				.show_ui(h, |c| {
					for ad in &stil_kata {
						if c.selectable_label(sec_stil == *ad, ad.clone()).clicked() {
							yazi.push(Yazi::StilVal(i, ad.clone()));
						}
					}
				});
			if h.button("Düzenle").on_hover_text("Stil yöneticisini aç").clicked() {
				stil_penceresi = true;
			}
			let kalan = (h.available_width() - 56.0).max(120.0);
			if paneller::secenekli_alan(h, &mut oyuncu, "Oyuncu", kalan * 0.5, || paneller::tekil(self.rows.iter().map(|satir| &satir.oyuncu))) {
				yazi.push(Yazi::OyuncuVal(i, oyuncu.clone()));
			}
			if paneller::secenekli_alan(h, &mut etki, "Efekt", kalan * 0.5, || paneller::tekil(self.rows.iter().map(|satir| &satir.etki))) {
				yazi.push(Yazi::EtkiVal(i, etki.clone()));
			}
			let sinir = ayarlar::sayi("Subtitle/Character Limit");
			let mut sayac = RichText::new(harf.to_string()).weak();
			if sinir > 0 && harf as i64 > sinir { sayac = RichText::new(harf.to_string()).color(h.visuals().error_fg_color).strong(); }
			h.label(sayac).on_hover_text("En uzun satırın karakter sayısı");
		});
		// Satır 2: katman, başlangıç, bitiş, süre, kenar boşlukları, etiketler.
		ui.horizontal_wrapped(|h| {
			if h.add(
				egui::DragValue::new(&mut katman)
					.range(0..=i32::MAX)
					.clamp_existing_to_range(false)
					.speed(0.1),
			)
			.on_hover_text("Katman")
			.changed()
			{
				yazi.push(Yazi::KatmanVal(i, katman));
			}
			if let Some(video) = self.video.as_ref().filter(|_| self.ek.kareyle) {
				// Sürükleme kapalı (hız 0): her adım ayrı bir geri alma kaydı olurdu.
				let kare = |h: &mut egui::Ui, deger: &mut i32, ipucu: &str| h.add(egui::DragValue::new(deger).speed(0.0).range(0..=i32::MAX)
					.clamp_existing_to_range(false).update_while_editing(false)).on_hover_text(format!("{ipucu} (kare)")).changed();
				let (mut ilk, mut bitis) = (video.bas_karesi(ms_bas), video.bitis_karesi(ms_son));
				let mut adet = bitis - ilk + 1;
				if kare(h, &mut ilk, "Başlangıç") { yazi.push(Yazi::BasVal(i, video.bas_zamani(ilk))); }
				if kare(h, &mut bitis, "Bitiş") { yazi.push(Yazi::SonVal(i, video.bitis_zamani(bitis))); }
				if kare(h, &mut adet, "Süre") { yazi.push(Yazi::SonVal(i, video.bitis_zamani(ilk + adet.max(1) - 1))); }
			} else {
				if cerceveli_alan(h, TextEdit::singleline(&mut bas)
					.desired_width(SAAT_GEN)
					.font(egui::TextStyle::Monospace))
					.on_hover_text("Başlangıç")
					.changed()
				{
					match ass_ms(&bas) {
						Ok(v) => yazi.push(Yazi::BasVal(i, v)),
						Err(e) => hatalar.push(e),
					}
				}
				if cerceveli_alan(h, TextEdit::singleline(&mut son)
					.desired_width(SAAT_GEN)
					.font(egui::TextStyle::Monospace))
					.on_hover_text("Bitiş")
					.changed()
				{
					match ass_ms(&son) {
						Ok(v) => yazi.push(Yazi::SonVal(i, v)),
						Err(e) => hatalar.push(e),
					}
				}
				if cerceveli_alan(h, TextEdit::singleline(&mut sure_metni)
					.desired_width(SAAT_GEN)
					.font(egui::TextStyle::Monospace))
					.on_hover_text("Süre")
					.changed()
				{
					match ass_ms(&sure_metni) {
						Ok(v) => yazi.push(Yazi::SonVal(i, ms_bas + v)),
						Err(e) => hatalar.push(e),
					}
				}
			}
			for (ipucu, kenar) in ["Sol kenar boşluğu", "Sağ kenar boşluğu", "Dikey kenar boşluğu"]
				.into_iter()
				.zip(&mut kenarlar)
			{
				h.add(egui::DragValue::new(kenar).range(0..=i32::MAX).clamp_existing_to_range(false))
					.on_hover_text(ipucu);
			}
		});
		// Satır 3: etiket düğmeleri ve CPS. Ayrı satır, ikinci satırın dar
		// panelde ortadan bölünmesini önler.
		ui.horizontal_wrapped(|h| {
			komut = self.bicim_dugmeleri(h, i);
			if let Some(etiket) = Self::etiket_menusu(h) {
				metin.insert_str(crate::islemler::bayt_konumu(&metin, imlec), etiket);
				yazi.push(Yazi::MetinVal(i, metin.clone()));
			}
			grup_sigdir(h, 110.0);
			let videolu = self.video.is_some();
			for (kareyle, ad) in [(false, "Zaman"), (true, "Kare")] {
				let secili = kareyle == (self.ek.kareyle && videolu);
				if h.add_enabled(videolu, egui::RadioButton::new(secili, ad)).on_hover_text("Süreleri zamanla ya da kare numarasıyla göster")
					.on_disabled_hover_text("Kare numarası için video aç").clicked() { self.ek.kareyle = kareyle; }
			}
			let mut ozgun = ayarlar::acik("Subtitle/Show Original");
			if h.checkbox(&mut ozgun, "Özgünü göster").on_hover_text("Satırın dosya açıldığındaki metnini göster").changed() {
				if let Err(hata) = ayarlar::cevir("Subtitle/Show Original") { hatalar.push(hata); }
			}
			let cps_metni = RichText::new(format!("CPS {cps:.1}"));
			h.label(match Self::cps_rengi(h, cps) { Some(renk) => cps_metni.color(renk), None => cps_metni.weak() });
		});
		if ayarlar::acik("Subtitle/Show Original") {
			let ozgun = self.rows.get(i).and_then(|satir| self.source_rows.get(&satir.id)).map_or("—", String::as_str);
			egui::Frame::new().stroke(ui.visuals().widgets.noninteractive.bg_stroke).fill(ui.visuals().faint_bg_color)
				.inner_margin(egui::Margin::symmetric(4, 2)).show(ui, |ui| {
				ui.set_width(ui.available_width());
				ScrollArea::vertical().id_salt("ozgun-metin").max_height(40.0).show(ui, |ui| ui.add(egui::Label::new(RichText::new(ozgun).weak()).selectable(true)));
			});
		}
		// Metin kutusu: görünür çerçeve ve kalan yüksekliğe yayılır (Aegisub gibi).
		let kalan_yuk = (ui.clip_rect().bottom() - ui.cursor().min.y - 34.0).max(54.0);
		let satir_yuk = ui.text_style_height(&egui::TextStyle::Body).max(1.0);
		let satirlar = ((kalan_yuk / satir_yuk).floor() as usize).max(3);
		let cerceve = egui::Frame::new()
			.stroke(ui.visuals().widgets.noninteractive.bg_stroke)
			.inner_margin(egui::Margin::same(2));
		let cikis = cerceve
			.show(ui, |kutu| {
				let genislik = kutu.available_width();
				metin_duzenle(kutu, &mut metin, i, self.dictionary.as_ref(), |alan| alan.desired_width(genislik)
					.desired_rows(satirlar).frame(egui::Frame::NONE))
			})
			.inner;
		Self::etiket_ipucu(ui, &cikis, &metin);
		let sag_tik = self.metin_sag_tik(&cikis.response, &mut metin, i);
		if let paneller::MetinIsi::Komut(kimlik) = sag_tik { komut = Some(kimlik); }
		if cikis.response.changed() || matches!(sag_tik, paneller::MetinIsi::Degisti) {
			yazi.push(Yazi::MetinVal(i, metin.clone()));
		}
		ui.horizontal(|h| {
			let ozgun = ayarlar::acik("Subtitle/Show Original");
			for (ad, kimlik, ipucu) in [
				("Özgüne dön", "edit/revert", "Metni dosya açıldığındaki haline getir"),
				("Tümünü temizle", "edit/clear", "Metni etiketleriyle birlikte sil"),
				("Metni temizle", "edit/clear/text", "Etiketleri bırak, metni sil"),
				("Özgünü ekle", "edit/insert_original", "Özgün metni imlecin yerine ekle"),
			] {
				if !ozgun && !kimlik.starts_with("edit/clear") { continue; }
				if h.button(ad).on_hover_text(ipucu).clicked() { komut = Some(kimlik); }
			}
		});
		if kenarlar != kenarlar_sabit {
			yazi.push(Yazi::Kenarlar(i, kenarlar));
		}
		if stil_penceresi {
			self.stil_win = true;
		}
		for e in hatalar {
			self.note = format!("saat hatası: {e}");
		}
		self.yazlari_uygula(yazi);
		if let Some(kimlik) = komut { self.komutu_calistir(kimlik, &ui.ctx().clone()); }
	}

	/// `fluent`: Fluent çerçevesi; değilse klasik Aegisub.
	fn masaustu_cerceve(&mut self, ui: &mut egui::Ui, fluent: bool) {
		self.ek.masaustu = true;
		// Keep the desktop's panel order at every width. The compact tabs
		// remain available through View and retain the same document state.
		let base = *self.ppp_base.get_or_insert_with(|| ui.ctx().pixels_per_point());
		ui.ctx().set_pixels_per_point(base * self.zoom);
		if self.secili.is_none() && !self.rows.is_empty() {
			self.secili = Some(0);
		}

		Panel::top("classic-menu").show(ui, |top| {
			ScrollArea::horizontal().id_salt("classic-menu-scroll").show(top, |menu| {
				if cfg!(target_os = "android") {
					menu.spacing_mut().interact_size.y = 29.0;
				}
				self.menu_cubugu(menu);
			});
			if !ayarlar::acik("App/Show Toolbar") { return; }
			top.separator();
			ScrollArea::horizontal().id_salt("classic-toolbar").show(top, |top| {
				top.horizontal(|bar| self.arac_cubugu(bar));
			});
		});

		Panel::bottom("classic-status").show(ui, |status| {
			status.horizontal(|row| {
				let name = self.path.as_deref().and_then(|path| std::path::Path::new(path).file_name())
					.and_then(|name| name.to_str()).unwrap_or("Yeni altyazı");
				let dirty = if self.belge_degisti() { "*" } else { "" };
				row.label(format!("{dirty}{name}"));
				row.separator();
				row.label(format!("{} satır", self.rows.len()));
				if !self.note.is_empty() && self.note != name {
					row.separator();
					let not = durum_notu(row, "klasik-durum", &self.note, false);
					row.add(egui::Label::new(not).truncate()).on_hover_text(&self.note);
				}
			});
		});

		if fluent {
			Panel::right("fluent-tools").default_size(168.0).show(ui, |side| {
				ScrollArea::vertical().show(side, |side| {
					side.heading("Araçlar");
					for (label, action) in [
						("Çeviri asistanı", Self::open_translation as fn(&mut Self)),
						("Zamanlamayı düzelt", Self::open_timing_processor),
						("Stil yöneticisi", |app: &mut Self| app.stil_win = true),
						("Yazı tipi toplayıcı", Self::open_font_collector),
						("Otomasyon", |app: &mut Self| app.lua_window = true),
						("Ayarlar", Self::tercihleri_ac),
					] {
						let selection = side.visuals().selection;
						let button = if label == "Çeviri asistanı" {
							egui::Button::new(RichText::new(label).color(selection.stroke.color)).fill(selection.bg_fill)
						} else {
							egui::Button::new(label)
						};
						if side.add_sized([side.available_width(), 28.0], button).clicked() { action(self); }
					}
				});
			});
		}

		let height = ui.available_height();
		let max_workspace = layout::workbench_max_height(height);
		let default_workspace = (height * 0.55).min(max_workspace);
		let ratio = self.video.as_ref().filter(|v| v.w > 0 && v.hgt > 0)
			.map(|v| v.preview_ratio.unwrap_or(v.w as f32 / v.hgt as f32));
		// Yüzde seçiliyse bölme videonun boyunu izler; "Sığdır"da video bölmeye uyar.
		let olcekli = self.video.as_ref()
			.filter(|_| matches!(self.ek.gorunum, Gorunum::Tam | Gorunum::VideoAltyazi) && !self.ek.ayrik_video)
			.and_then(|v| Some((v.olcek_yuzdesi?, v.w as f32, v.hgt as f32)))
			.map(|(yuzde, gen, yuk)| {
				let kare = layout::video_frame_size([ratio.map_or(gen, |oran| yuk * oran), yuk], [1.0; 2], Some(yuzde), ui.ctx().pixels_per_point());
				let sesli = self.audio.is_some() && self.ek.gorunum == Gorunum::Tam && !fluent;
				(yuzde, layout::videoya_gore(ui.available_width(), max_workspace, kare, [self.ek.video_pay[0] + BOLME_ARASI, self.ek.video_pay[1], self.ek.video_pay[2]], sesli))
			});
		// Yükseklik yalnız ölçek, video ya da pencere değişince verilir; arada ayraç elle taşınabilir.
		let yerlesim = olcekli.map(|(yuzde, (_, yuk))| (yuzde, yuk.round() as i32, max_workspace.round() as i32));
		let yeni_yuk = (yerlesim != self.ek.video_yerlesim).then(|| olcekli.map_or(default_workspace, |(_, (_, yuk))| yuk));
		self.ek.video_yerlesim = yerlesim;
		if yeni_yuk.is_some() { ui.ctx().request_repaint(); }
		let calisma = Panel::top("classic-workbench").resizable(true).default_size(default_workspace);
		match yeni_yuk { Some(yuk) => calisma.exact_size(yuk), None => calisma.size_range(0.0..=max_workspace) }
			.frame(if fluent {
				egui::Frame::NONE.fill(ui.visuals().panel_fill).inner_margin(egui::Margin::same(8))
			} else {
				egui::Frame::NONE
			})
			.show(ui, |workbench| {
				// The grid and status keep their space when an editor panel scrolls.
				let space = workbench.available_rect_before_wrap();
				let mut b = layout::bolmeler_ust(space.width(), space.height(), ratio);
				if let Some((_, (gen, _))) = olcekli { b.video_gen = gen; b.sag_gen = space.width() - gen; }
				if matches!(self.ek.gorunum, Gorunum::SesAltyazi | Gorunum::Altyazi) {
					b.video_gen = 0.0;
					b.sag_gen = space.width();
				}
				// Aegisub gibi ses yokken yeri düzenleme kutusuna kalır.
				if matches!(self.ek.gorunum, Gorunum::VideoAltyazi | Gorunum::Altyazi) || self.audio.is_none() {
					b.ses_yuk = 0.0;
				} else if !fluent {
					// Alttaki ayraçla verilen yükseklik (`Audio/Display Height`).
					let kayitli = ayarlar::degismis("Audio/Display Height").then(|| ayarlar::sayi("Audio/Display Height") as f32);
					if let Some(yuk) = self.ek.ses_yuk.or(kayitli) { b.ses_yuk = yuk.min(b.ust_yuk - 150.0).max(90.0); }
				}
				let (rect, _) = workbench.allocate_exact_size(space.size(), egui::Sense::hover());
				let divider = egui::pos2(rect.left() + b.video_gen, rect.top());
				let right_size = (b.sag_gen - 4.0).max(0.0);
				let video = egui::Rect::from_min_size(rect.min, egui::vec2((b.video_gen - BOLME_ARASI).max(0.0), b.ust_yuk));
				let audio_height = if fluent { 0.0 } else { b.ses_yuk };
				let audio = egui::Rect::from_min_size(divider, egui::vec2(right_size, audio_height));
				let edit = egui::Rect::from_min_size(
					egui::pos2(divider.x, audio.bottom()), egui::vec2(right_size, b.ust_yuk - audio_height));
				if audio_height > 0.0 {
					let cizgi = egui::Rect::from_x_y_ranges(audio.x_range(), audio.bottom() - 3.0..=audio.bottom() + 3.0);
					let tut = workbench.interact(cizgi, workbench.scope_id().with("ses-ayraci"), egui::Sense::drag())
						.on_hover_cursor(egui::CursorIcon::ResizeVertical);
					if tut.dragged() { self.ek.ses_yuk = Some(audio_height + workbench.input(|girdi| girdi.pointer.delta().y)); }
					if tut.drag_stopped() {
						let _ = ayarlar::yaz("Audio/Display Height", &format!("{:.0}", audio_height)).and_then(|()| ayarlar::kaydet());
						self.ek.ses_yuk = None;
					}
					let renk = if tut.hovered() || tut.dragged() { workbench.visuals().selection.bg_fill } else { workbench.visuals().widgets.noninteractive.bg_stroke.color };
					workbench.painter().hline(cizgi.x_range(), audio.bottom(), egui::Stroke::new(1.0, renk));
				}
				self.ek.video_bolme = video.size();
				self.classic_pane(workbench, "classic-video", video, |app, ui| {
					if app.video.is_some() && app.ek.ayrik_video {
						ui.label("Video ayrı pencerede.");
						if ui.button("Buraya al").clicked() { app.ek.ayrik_video = false; }
					} else if app.video.is_some() {
						app.video_paneli(ui);
					} else if ui.button("Video aç…").clicked() {
						app.tarayici_ac(SecimTur::Video);
					}
				});
				self.classic_pane(workbench, "classic-audio", audio, |app, ui| {
					if app.audio.is_some() {
						app.ses_icerik(ui, false);
					} else if ui.button("Ses aç…").clicked() {
						app.tarayici_ac(SecimTur::Ses);
					}
				});
				self.classic_pane(workbench, "classic-editor", edit, |app, ui| {
					if fluent {
						app.duzen_kutusu(ui, false);
					} else {
						app.aegisub_duzen_kutusu(ui);
					}
				});
			});
		if self.ek.gorunum != Gorunum::Tam && self.ek.gorunum != Gorunum::VideoAltyazi && !self.ek.ayrik_video {
			// Video görünmüyorken verilen oynatma komutu sonradan çalışmasın.
			self.oynat_komutu = None;
		}
		if fluent && self.audio.is_some() && matches!(self.ek.gorunum, Gorunum::Tam | Gorunum::SesAltyazi) {
			let height = (ui.available_height() * 0.42).min(150.0);
			Panel::top("fluent-audio").exact_size(height).show(ui, |audio| {
				ScrollArea::vertical().id_salt("fluent-waveform").max_height(height).show(audio, |audio| {
					self.ses_icerik(audio, false);
				});
			});
		}
		CentralPanel::default().show(ui, |grid| self.grid_icerik(grid, false));
		if self.dialog.is_some() {
			egui::Window::new("Makro formu").show(ui.ctx(), |form| self.form_icerik(form, false));
		}
		self.diyaloglar(ui);
	}

	fn classic_pane(
		&mut self, parent: &mut egui::Ui, id: &'static str, rect: egui::Rect,
		content: impl FnOnce(&mut Self, &mut egui::Ui),
	) {
		if rect.width() <= 0.0 || rect.height() <= 0.0 {
			return;
		}
		let mut pane = parent.new_child(egui::UiBuilder::new().id_salt(id)
			.max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
		pane.set_clip_rect(rect.intersect(parent.clip_rect()));
		ScrollArea::vertical().id_salt(id).auto_shrink(false).show(&mut pane, |ui| content(self, ui));
	}

}

impl GridApp {
	/// Form düğme gönderimi: tüm alan değerleri ABI'ye yazılır, sonra düğme
	/// seçimi kaydedilir (masaüstü ve mobil ortak).
	fn form_gonder(&mut self, bi: usize, ad: &str) {
		let Some(fd) = self.dialog.as_mut() else { return };
		let h = fd.handle;
		let mut yaz = 0usize;
		for (i, a2) in fd.alanlar.iter().enumerate() {
			if a2.sinif != "label" {
				let c = CString::new(a2.deger.clone())
					.map(|c| unsafe { velnosub_abi_dialog_set(h, i as c_int, c.as_ptr()) })
					.unwrap_or(-1);
				if c == 0 {
					yaz += 1;
				}
			}
		}
		let secim = unsafe { velnosub_abi_dialog_show(h, bi as c_int) };
		self.note = format!(
			"form: düğme {} ({ad}) — {yaz}/{evet} alan tip yanı: {secim}",
			bi + 1,
			evet = fd.alanlar.iter().filter(|x| x.sinif != "label").count(),
		);
	}
}

impl Drop for GridApp {
	fn drop(&mut self) {
		if let Some(form) = self.macro_form.take() {
			unsafe { velnosub_abi_macro_abort(form.token) };
		}
		#[cfg(target_os = "android")]
		{
			unsafe { velnosub_abi_document_set_wake(None) };
			*DOCUMENT_UI.lock().unwrap_or_else(|e| e.into_inner()) = None;
			if let Some(snapshot) = self.android_saved_snapshot.take() {
				Self::remove_saf_stage(&snapshot);
			}
		}
		Self::gecmisi_temizle(&mut self.undo_s);
		Self::gecmisi_temizle(&mut self.redo_s);
		if let Some(h) = self.handle {
			unsafe { velnosub_abi_close(h) };
		}
		if let Some(v) = self.video.take() {
			unsafe { velnosub_abi_video_close(v.handle) };
		}
		if let Some(a) = self.audio.take() {
			unsafe { velnosub_abi_audio_close(a.handle) };
		}
	}
}

impl eframe::App for GridApp {
	#[cfg(target_os = "android")]
	fn raw_input_hook(&mut self, ctx: &egui::Context, girdi: &mut egui::RawInput) {
		let [sol, ust, sag, alt] = crate::KENARLAR.lock().unwrap_or_else(|e| e.into_inner()).map(|px| px as f32 / ctx.pixels_per_point());
		let yeni_kare = crate::KLAVYE.lock().unwrap_or_else(|e| e.into_inner()).uygula(ctx, &mut girdi.events);
		if yeni_kare { ctx.request_repaint(); }
		girdi.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 { left: sol, right: sag, top: ust, bottom: alt }));
	}

	fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
		#[cfg(windows)]
		{
			let file = self.path.as_deref().and_then(|p| std::path::Path::new(p).file_name())
				.and_then(|name| name.to_str()).unwrap_or("Yeni altyazı");
			let prefix = if self.belge_degisti() { "*" } else { "" };
			let title = format!("{prefix}{file} — Velnosub");
			let close_requested = ui.input(|input| input.viewport().close_requested());
			if close_requested && self.belge_degisti() && !self.windows_close {
				ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
				self.bekleyen_belge = Some(PendingDocumentAction::Close);
			}
			if !self.windows_close && self.bekleyen_belge.is_none() && self.pending_video.is_none() {
				if let Some(path) = ui.input(|input| input.raw.dropped_files.iter()
					.map(|file| file.path().to_path_buf()).find(|path| !path.as_os_str().is_empty())) {
					let extension = path.extension().and_then(|part| part.to_str()).unwrap_or_default().to_ascii_lowercase();
					let supports = |tur| {
						let mut browser = Tarayici::yeni();
						browser.tur = tur;
						browser.uzantilar().contains(&extension.as_str())
					};
					let text = path.to_string_lossy();
					if supports(SecimTur::Altyazi) {
						if let Err(error) = self.belge_ac(&text) { self.note = error; }
					} else if supports(SecimTur::Video) {
						self.video_ac(&text);
					} else if supports(SecimTur::Ses) {
						self.ses_ac(&text);
					}
				}
			}
			let window_title = egui::Id::unique("windows-document-title");
			if ui.ctx().data_mut(|data| {
				if data.get_temp::<String>(window_title).as_ref() == Some(&title) { return false; }
				data.insert_temp(window_title, title.clone());
				true
			}) { ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title)); }
		}
		self.refresh_appearance(ui.ctx());
		#[cfg(target_os = "android")]
		if self.handle.is_some() && !self.android_ready {
			self.android_ready = true;
			crate::not_yaz("A4 editor ready");
		}
		self.presence_guncelle();
		self.ses_yukleme_sonucu(ui);
		self.video_yukleme_sonucu(ui.ctx());
		#[cfg(target_os = "android")]
		{
			{
				let mut context = DOCUMENT_UI.lock().unwrap_or_else(|e| e.into_inner());
				if context.is_none() {
					*context = Some(ui.ctx().clone());
					ui.ctx().add_plugin(klavye::YenidenBaslatma);
					ui.ctx().on_end_pass("klavye", std::sync::Arc::new(|ui| crate::klavyeye_bildir(ui.ctx())));
					unsafe { velnosub_abi_document_set_wake(Some(wake_document_ui)) };
				}
			}
			self.android_belge_sonucu(ui.ctx());
			let close_requested = unsafe { velnosub_abi_document_take_close() } != 0;
			// On older Android versions the native input queue can consume Back
			// before the Activity receives onBackPressed.
			let legacy_back = android_activity::AndroidApp::sdk_version() < 33
				&& ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::BrowserBack));
			if self.android_belge.is_some()
				&& !matches!(self.android_belge, Some(AndroidBelge::Ac(SecimTur::Video))) {
				return;
			}
			if (close_requested || legacy_back) && self.pending_video.is_some() {
				self.cancel_video_open();
			} else if (close_requested || legacy_back) && self.android_belge.is_none() {
				if let Some(form) = self.macro_form.take() {
					self.abort_macro(form);
					return;
				}
				if !pencereler::geri_tusu(ui.ctx()) && self.bekleyen_belge.is_none() {
					self.bekleyen_belge = Some(PendingDocumentAction::Close);
					if !self.belge_degisti() {
						self.finish_pending_document();
						return;
					}
				}
			}
		}
		let video_loading = self.pending_video.is_some() || self.video_file_transfer_pending();
		if video_loading {
			self.video_loading_window(ui.ctx());
		}
		if self.macro_form.is_some() {
			self.macro_dialog(ui.ctx());
			self.translation_window(ui.ctx());
			self.spelling_window(ui.ctx());
			return;
		}
		self.belge_pencereleri(ui.ctx());
		#[cfg(windows)]
		if self.windows_close {
			ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
			return;
		}
		self.lua_yonet(ui.ctx());
		if self.macro_form.is_some() {
			ui.ctx().request_repaint();
			return;
		}
		self.komut_paleti(ui.ctx());
		self.hotkey_dialog(ui.ctx());
		let etkin = match self.duzen {
			Duzen::Otomatik => {
				// Zoom'lu noktaları iki eksende de yerel (taban ppp)
				// boyuta indir: 640–800 pt yerel yatay ekran, 0.8× zoom
				// yüzünden yanlışlıkla Aegisub'a geçmesin. ppp_base yoksa
				// (henüz masaüstüne girilmediyse) boyut değişmez.
				let ppp = ui.ctx().pixels_per_point();
				let taban = self.ppp_base.unwrap_or(ppp);
				match layout::sec_taban(
					ui.available_width(),
					ui.available_height(),
					ppp,
					taban,
				) {
					Yerlesim::Aegisub => Duzen::Masaustu,
					Yerlesim::Mobil => Duzen::Mobil,
				}
			}
			d => d,
		};
		// ölçek tabana döner: Mobil'e masaüstü zoom'u sızmaz; Masaustu'ya
		// her girişte ppp_base yeniden alınır (reset sonrası taban = taban)
		if !matches!(etkin, Duzen::Masaustu | Duzen::Fluent) {
			if let Some(b) = self.ppp_base.take() {
				ui.ctx().set_pixels_per_point(b);
			}
		}
		if !video_loading && self.bekleyen_belge.is_none() && self.command_query.is_none()
			&& self.translation.is_none() && self.macro_form.is_none() && !self.hotkeys_window {
			self.kisayollari_isle(ui);
		}
		self.ek_isler(ui.ctx());
		// Kök alan sistem çubuklarının ve klavyenin altına da uzanır; içerik onların dışında kalır.
		let (tam, icerik) = (ui.ctx().viewport_rect(), ui.ctx().content_rect());
		if tam != icerik { ui.painter().rect_filled(tam, 0.0, ui.visuals().panel_fill); }
		let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(icerik));
		match etkin {
			Duzen::Secim => {
				CentralPanel::default().show(ui, |su| {
					self.secim_ekrani(su);
				});
			}
			Duzen::Mobil => self.mobil_cerceve(ui),
			Duzen::Masaustu | Duzen::Fluent => self.masaustu_cerceve(ui, etkin == Duzen::Fluent),
			Duzen::Otomatik => {}
		}
		if self.ses_win && self.audio.is_some() {
			let mut acik = true;
			let ekran = ui.max_rect().size();
			egui::Window::new("Ses zamanlama")
				.open(&mut acik)
				.resizable(true)
				.default_size(egui::vec2(
					(ekran.x * 0.9).clamp(340.0, 1100.0),
					(ekran.y * 0.85).clamp(260.0, 700.0),
				))
				.min_width(340.0)
				.show(ui.ctx(), |p| {
					self.ses_icerik(p, false);
				});
			// "Küçült" içeride `ses_win`i kapatır; X ise `acik`ı.
			self.ses_win = acik && self.ses_win;
		}
		if !video_loading {
			if self.pending_video.is_some() || self.video_file_transfer_pending() {
				self.video_loading_window(ui.ctx());
			} else {
				self.translation_window(ui.ctx());
				self.spelling_window(ui.ctx());
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// Real Android ABI benchmark: also runs on physical ARM64 when
	// tools/cross/apk-ui/test-adb.sh is invoked with the ARM64 test binary.
	#[cfg(target_os = "android")]
	#[test]
	fn android_large_document_and_hd_seek() {
		let _sira = belge_sirasi();
		use std::hash::{Hash, Hasher};
		use std::time::Instant;
		let root = std::path::PathBuf::from(std::env::var_os("VELNOSUB_TEST_ROOT")
			.expect("Android fixture directory"));
		std::env::set_var("VELNOSUB_CONFIG_JSON", root.join("src/libresrc/default_config.json"));
		let seed = std::fs::read_to_string(root.join("tools/cross/apk-ui/seed/karaskel-dene.ass")).unwrap();
		let (header, events) = seed.split_once("[Events]").unwrap();
		let format = events.lines().find(|line| line.starts_with("Format:")).unwrap();
		let row = events.lines().find(|line| line.starts_with("Dialogue:")).unwrap();
		let mut large = format!("{header}[Events]\n{format}\n");
		for _ in 0..5000 { large.push_str(row); large.push('\n'); }
		let document = root.join("performance-5000.ass");
		std::fs::write(&document, large).unwrap();
		let start = Instant::now();
		let app = GridApp::new(Some(document.to_string_lossy().into_owned()), None);
		assert!(app.handle.is_some(), "{}", app.note);
		assert_eq!(app.rows.len(), 5000);
		println!("Android 5000-row editor open: {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
		drop(app);
		let _ = std::fs::remove_file(document);

		extern "C" fn never_cancel(_: *const std::ffi::c_void) -> c_int { 0 }
		struct VideoHandle(c_int);
		impl Drop for VideoHandle {
			fn drop(&mut self) { unsafe { velnosub_abi_video_close(self.0) }; }
		}
		let path = CString::new(root.join("performance-1080p.mp4").to_string_lossy().as_bytes()).unwrap();
		let handle = unsafe { velnosub_ui_open_video(path.as_ptr(), never_cancel, std::ptr::null()) };
		assert!(handle >= 0, "{}", last_error());
		let video = VideoHandle(handle);
		let (mut width, mut height, mut fps, mut frames) = (0, 0, 0.0, 0);
		assert_eq!(unsafe { velnosub_abi_video_geom(video.0, &mut width, &mut height, &mut fps, &mut frames) }, 0);
		assert_eq!((width, height, frames), (1920, 1080, 72));
		let mut pixels = vec![0u8; (width * height * 4) as usize];
		let order = [53, 7, 69, 24, 44, 1, 0, 71, 53];
		let digest = |pixels: &[u8]| {
			let mut hasher = std::collections::hash_map::DefaultHasher::new();
			pixels.hash(&mut hasher);
			hasher.finish()
		};
		let read = |frame, pixels: &mut [u8]| {
			assert_eq!(unsafe { velnosub_abi_video_frame(video.0, frame, pixels.as_mut_ptr(), pixels.len() as c_int) }, pixels.len() as c_int);
		};
		let mut reference = std::collections::BTreeMap::new();
		for frame in 0..frames {
			read(frame, &mut pixels);
			if order.contains(&frame) { reference.insert(frame, digest(&pixels)); }
		}
		assert_eq!(reference.values().collect::<std::collections::BTreeSet<_>>().len(), reference.len());
		for frame in order {
			let start = Instant::now();
			read(frame, &mut pixels);
			println!("Android 1080p seek frame {frame}: {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
			assert_eq!(digest(&pixels), reference[&frame]);
		}
	}

	#[test]
	fn video_loading_modal_animates_and_respects_cancellation_mode() {
		let ctx = egui::Context::default();
		let frame = |time: f64, event: Option<egui::Event>, cancellable: bool| {
			let mut cancelled = false;
			let input = egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 760.0))),
				time: Some(time),
				events: event.into_iter().collect(),
				..Default::default()
			};
			let mut output = ctx.run_ui(input, |ui| {
				cancelled = video_loading_dialog(ui.ctx(), "Video hazırlanıyor…", cancellable);
			});
			output.textures_delta.clear();
			(cancelled, output.shapes)
		};
		let first = frame(0.3, None, true);
		let second = frame(0.6, None, true);
		assert!(!first.0 && !second.0);
		assert_ne!(first.1, second.1, "the wave should move between frames");
		let escape = || egui::Event::Key {
			key: egui::Key::Escape,
			physical_key: None,
			pressed: true,
			repeat: false,
			modifiers: egui::Modifiers::NONE,
		};
		assert!(!frame(0.8, Some(escape()), false).0);
		assert!(frame(1.0, Some(escape()), true).0);
	}

	#[test]
	fn video_loading_progress_lengthens_the_active_indicator() {
		let ctx = egui::Context::default();
		let frame = |ilerleme: Option<f32>| {
			let input = egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 760.0))),
				time: Some(0.5),
				..Default::default()
			};
			let mut output = ctx.run_ui(input, |ui| {
				video_loading_dialog_progress(ui.ctx(), "Video hazırlanıyor", Some("Kareler dizinleniyor"), ilerleme, true);
			});
			output.textures_delta.clear();
			output.shapes
		};
		// İlk kareler pencere boyutlandırma turudur; ölçüm sonrasına bırakılır.
		frame(Some(0.5));
		frame(Some(0.5));
		assert_ne!(frame(Some(0.2)), frame(Some(0.8)), "etkin çubuk ilerlemeyle değişmeli");
	}

	#[test]
	fn material_accent_uses_a_readable_selection_foreground() {
		for (mode, accent, surface) in [
			(Tema::Koyu, 0xcab4ff, 0x201c29),
			(Tema::Acik, 0x6744a5, 0xfaf6ff),
			(Tema::Koyu, 0x407273, 0x151e1d),
		] {
			let mut style = egui::Style::default();
			apply_material_colors(&mut style, (mode, accent, surface, true));
			let selection = style.visuals.selection;
			assert!(kontrast(selection.stroke.color, selection.bg_fill) >= 4.5);
			assert!(kontrast(style.visuals.strong_text_color(), style.visuals.panel_fill) >= 4.5, "kalın başlık okunmalı");
			let basili = style.visuals.widgets.active;
			assert!(kontrast(basili.fg_stroke.color, basili.bg_fill) >= 4.5, "basılı düğme okunmalı");
			assert!(kontrast(style.visuals.weak_text_color.unwrap(), style.visuals.panel_fill) >= 7.0);
		}
	}

	/// Gerçek bir bölümle süre ölçümü: VELNOSUB_OLCUM_VIDEO ve VELNOSUB_OLCUM_ASS gerekir.
	#[test]
	fn m3_belirsiz_zamanlamasi_resmi_degerlerde() {
		let [bir, iki] = super::m3_belirsiz_parcalar(0.25);
		assert!(bir.0 == 0.0 && bir.1 > 0.0 && iki == (0.0, 0.0), "{bir:?} {iki:?}");
		let [bir, iki] = super::m3_belirsiz_parcalar(1.25);
		assert!(bir == (1.0, 1.0) && iki.1 > iki.0 && iki.0 > 0.0, "{bir:?} {iki:?}");
		assert_eq!(super::m3_belirsiz_parcalar(1.75), super::m3_belirsiz_parcalar(0.0));
	}

	#[test]
	fn m3_dalga_yalniz_orta_aralikta() {
		assert!(!super::m3_dalga_var(0.10) && super::m3_dalga_var(0.11));
		assert!(super::m3_dalga_var(0.94) && !super::m3_dalga_var(0.95));
	}

	#[test]
	#[ignore = "yerel video ister"]
	fn olcum() {
		let _sira = belge_sirasi();
		use std::time::Instant;
		extern "C" fn iptal_yok(_: *const std::ffi::c_void) -> c_int { 0 }
		test_koku();
		let ortam = |ad| std::env::var(ad).expect(ad);
		let olc = |ad: &str, tekrar: u32, is: &mut dyn FnMut()| {
			let mut sureler: Vec<f64> = (0..tekrar).map(|_| { let bas = Instant::now(); is(); bas.elapsed().as_secs_f64() * 1000.0 }).collect();
			sureler.sort_by(f64::total_cmp);
			println!("OLCUM {ad:<34} ort {:8.2}  orta {:8.2}  en çok {:8.2} ms", sureler.iter().sum::<f64>() / f64::from(tekrar), sureler[sureler.len() / 2], sureler[sureler.len() - 1]);
		};
		let mut app = None;
		olc("altyazıyı aç", 1, &mut || app = Some(GridApp::new(Some(ortam("VELNOSUB_OLCUM_ASS")), None)));
		let mut app = app.unwrap();
		assert!(app.handle.is_some(), "{}", app.note);
		let yol = CString::new(ortam("VELNOSUB_OLCUM_VIDEO")).unwrap();
		let mut kol = -1;
		olc("videoyu aç", 1, &mut || kol = unsafe { velnosub_ui_open_video(yol.as_ptr(), iptal_yok, std::ptr::null()) });
		assert!(kol >= 0, "{}", last_error());
		let (gen, yuk, _, _) = video_geom(kol).unwrap();
		let (gen, yuk) = (gen as usize, yuk as usize);
		olc("konuma git (12 ayrı yer)", 12, &mut { let mut k = 0; move || { k += 2500; video_kare(kol, k, gen, yuk).unwrap(); } });
		video_kare(kol, 6200, gen, yuk).unwrap();
		let mut son = Vec::new();
		olc("sıralı kare çöz", 120, &mut { let mut k = 6200; let son = &mut son; move || { k += 1; *son = video_kare(kol, k, gen, yuk).unwrap(); } });
		olc("BGRA dönüştür", 20, &mut || { std::hint::black_box(bgra_to_image(&son, gen, yuk)); });

		let ctx = egui::Context::default();
		let h = app.handle.unwrap();
		olc("önizlemeyi aç", 1, &mut || { app.oniz_hazirla(&ctx, h, gen, yuk, true); });
		let mut tampon = Vec::new();
		assert!(app.oniz.acik, "{:?}", app.oniz.hata);
		for (ad, bas) in [("altyazı: boş/normal sahne", 600_000), ("altyazı: 1000 satırlık sahne", 258_300)] {
			olc(ad, 30, &mut { let mut ms = bas; let tampon = &mut tampon; move || { ms += 42; cozucu::altyazi_ciz(h, ms, gen, yuk, tampon).unwrap(); } });
		}
		app.secili = Some(100);
		app.duzen = Duzen::Masaustu;
		olc("arayüz karesi (videosuz)", 60, &mut || {
			let mut cikti = ctx.run_ui(egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1900.0, 1000.0))), ..Default::default()
			}, |ui| { let ctx = ui.ctx().clone(); app.ek_isler(&ctx); app.masaustu_cerceve(ui, false); });
			std::hint::black_box(ctx.tessellate(std::mem::take(&mut cikti.shapes), 1.0));
			cikti.textures_delta.clear();
		});
		olc("metin düzenle (yeni geçmiş)", 10, &mut || { app.son_an = None; app.yazlari_uygula(vec![Yazi::MetinVal(100, "deneme".into())]); });
		olc("metin düzenle (yazarken)", 10, &mut || app.yazlari_uygula(vec![Yazi::MetinVal(100, "deneme 2".into())]));
		let h = app.handle.unwrap();
		olc("düzenleme sonrası önizleme", 5, &mut || {
			app.yazlari_uygula(vec![Yazi::MetinVal(100, "deneme 3".into())]);
			app.oniz_hazirla(&ctx, h, gen, yuk, true);
		});
		olc("geri al", 5, &mut || app.geri_al());

		// Arka plan çözücüsüyle arayüz döngüsü; ses açılmaz.
		let ilk = bgra_to_image(&video_kare(kol, 0, gen, yuk).unwrap(), gen, yuk);
		app.load_video(&ctx, ReadyVideo { opened: OpenedVideo(Some(kol)), path: ortam("VELNOSUB_OLCUM_VIDEO"), first_frame: ilk }).unwrap();
		let kare = |app: &mut GridApp| {
			let bas = Instant::now();
			let mut cikti = ctx.run_ui(egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1900.0, 1000.0))), ..Default::default()
			}, |ui| app.masaustu_cerceve(ui, false));
			std::hint::black_box(ctx.tessellate(std::mem::take(&mut cikti.shapes), 1.0));
			cikti.textures_delta.clear();
			bas.elapsed().as_secs_f64() * 1000.0
		};
		for _ in 0..3 { kare(&mut app); }
		let medyan = |app: &mut GridApp| {
			let mut sureler: Vec<f64> = (0..60).map(|_| kare(app)).collect();
			sureler.sort_by(f64::total_cmp);
			(sureler[30], sureler[59])
		};
		let (orta, en_cok) = medyan(&mut app);
		println!("OLCUM arayüz karesi (video): orta {orta:.1} en çok {en_cok:.1} ms");
		let ses_yolu = ortam("VELNOSUB_OLCUM_VIDEO");
		let bas = Instant::now();
		let ses = GridApp::audio_open(&ses_yolu, &std::sync::atomic::AtomicBool::new(false)).unwrap();
		app.load_audio(ses, ses_yolu).unwrap();
		println!("OLCUM sesi aç {} ms", bas.elapsed().as_millis());
		for kip in [SesMod::Dalga, SesMod::Spektrum] {
			let ses = app.audio.as_mut().unwrap();
			ses.mod_ = kip;
			ses.d0 = 0;
			let ad = if kip == SesMod::Dalga { "dalga" } else { "spektrum" };
			let (orta, en_cok) = medyan(&mut app);
			println!("OLCUM arayüz karesi (video + {ad}): orta {orta:.1} en çok {en_cok:.1} ms");
			let mut sureler: Vec<f64> = (0..30).map(|i| {
				let ses = app.audio.as_mut().unwrap();
				ses.d0 = i * 48_000;
				kare(&mut app)
			}).collect();
			sureler.sort_by(f64::total_cmp);
			println!("OLCUM   kaydırırken 10 sn {ad}: orta {:.1} en çok {:.1} ms", sureler[15], sureler[29]);
		}
		let ses = app.audio.take().unwrap();
		unsafe { velnosub_abi_audio_close(ses.handle) };
		for hedef in [5_000, 20_000, 33_000] {
			app.video.as_mut().unwrap().frame = hedef;
			let bas = Instant::now();
			let mut en_cok = 0f64;
			while app.video.as_ref().unwrap().resim.as_ref().is_none_or(|(hazir, _)| *hazir != hedef) {
				en_cok = en_cok.max(kare(&mut app));
				assert!(bas.elapsed().as_secs() < 10);
				std::thread::sleep(std::time::Duration::from_millis(4));
			}
			println!("OLCUM konuma git {hedef}: görüntü {} ms sonra, arayüz en çok {en_cok:.1} ms", bas.elapsed().as_millis());
		}
		for (ad, ms) in [("normal sahne", 600_000), ("1000 satırlık sahne", 257_000)] {
			let video = app.video.as_mut().unwrap();
			video.frame = video.zamandaki_kare(ms);
			video.oynatmayi_baslat(&mut VideoIstek::default(), ms, 5000);
			let mut gelen = std::collections::BTreeSet::new();
			let mut sureler = Vec::new();
			let bas = Instant::now();
			while app.video.as_ref().unwrap().oynat {
				sureler.push(kare(&mut app));
				gelen.extend(app.video.as_ref().unwrap().resim.as_ref().map(|(kare, _)| *kare));
				assert!(bas.elapsed().as_secs() < 10);
				std::thread::sleep(std::time::Duration::from_millis(8));
			}
			sureler.sort_by(f64::total_cmp);
			println!("OLCUM oynat {ad}: 5 sn'de {}/120 kare, arayüz orta {:.1} en çok {:.1} ms", gelen.len(), sureler[sureler.len() / 2], sureler[sureler.len() - 1]);
		}
	}

	/// Klasik düzeni penceresiz çizer, menüleri sahte fare olaylarıyla açar.
	/// Çekirdek tek iş parçacıklı olduğundan belge testinin içinden çağrılır.
	fn masaustu_menuleri(app: &mut GridApp) {
		fn metinler(sekil: &egui::Shape, liste: &mut Vec<(String, egui::Rect)>) {
			match sekil {
				egui::Shape::Text(yazi) => liste.push((yazi.galley.text().to_owned(), yazi.visual_bounding_rect())),
				egui::Shape::Vec(ic) => ic.iter().for_each(|sekil| metinler(sekil, liste)),
				_ => {}
			}
		}
		let ctx = egui::Context::default();
		let mut zaman = 0.0;
		let mut kare = |app: &mut GridApp, events: Vec<egui::Event>| {
			zaman += 0.5;
			let girdi = egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1370.0, 880.0))),
				time: Some(zaman), events, ..Default::default()
			};
			let mut cikti = ctx.run_ui(girdi, |ui| {
				app.masaustu_cerceve(ui, app.duzen == Duzen::Fluent);
				let ctx = ui.ctx().clone();
				app.ek_pencereler(&ctx);
			});
			cikti.textures_delta.clear();
			let mut liste = Vec::new();
			for sekil in &cikti.shapes { metinler(&sekil.shape, &mut liste); }
			liste
		};
		let tus = |pos, button, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE };
		let bul = |liste: &[(String, egui::Rect)], ad: &str| liste.iter().find(|(metin, _)| metin == ad)
			.unwrap_or_else(|| panic!("{ad} yok: {:?}", liste.iter().map(|(metin, _)| metin).collect::<Vec<_>>())).1.center();
		let sag = egui::PointerButton::Secondary;
		let duzen = std::mem::replace(&mut app.duzen, Duzen::Masaustu);
		app.secili = Some(0);
		app.rows[0].text = "bir iki üç".into();
		// Yakınlaştırma ilk karede uygulanır, yerleşim sonraki karelerde oturur.
		for _ in 0..3 { kare(app, vec![]); }
		let ilk = kare(app, vec![]);
		let yer = ilk.iter().filter(|(metin, _)| metin == "bir iki üç").min_by(|a, b| a.1.top().total_cmp(&b.1.top())).expect("metin kutusu").1.center();

		let kimlik = komutlar::metin_kimligi(0);
		let mut durum = TextEdit::load_state(&ctx, kimlik).unwrap_or_default();
		let secim = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(10));
		durum.cursor.set_char_range(Some(secim));
		durum.store(&ctx, kimlik);
		ctx.memory_mut(|bellek| bellek.request_focus(kimlik));
		kare(app, vec![egui::Event::PointerMoved(yer)]);
		kare(app, vec![tus(yer, sag, true)]);
		kare(app, vec![tus(yer, sag, false)]);
		let menu = kare(app, vec![]);
		for ad in ["Kes", "Kopyala", "Yapıştır", "Tümünü seç"] { bul(&menu, ad); }
		let kalan = TextEdit::load_state(&ctx, kimlik).and_then(|durum| durum.cursor.char_range()).expect("seçim");
		assert_eq!(kalan.as_sorted_char_range(), secim.as_sorted_char_range(), "sağ tık seçimi bozmamalı");

		let baslik = bul(&menu, "Stil");
		let bos = egui::pos2(1300.0, 860.0);
		kare(app, vec![egui::Event::PointerMoved(bos)]);
		kare(app, vec![tus(bos, egui::PointerButton::Primary, true)]);
		kare(app, vec![tus(bos, egui::PointerButton::Primary, false)]);
		kare(app, vec![egui::Event::PointerMoved(baslik)]);
		kare(app, vec![tus(baslik, sag, true)]);
		kare(app, vec![tus(baslik, sag, false)]);
		let menu = kare(app, vec![]);
		assert!(menu.iter().any(|(metin, _)| metin == "Katman"), "sütun menüsü açılmalı; boş Katman sütunu başlıkta yoktur");

		app.ek.hakkinda_acik = true;
		kare(app, vec![]);
		bul(&kare(app, vec![]), "Aegisub çekirdeği üzerine kurulu altyazı düzenleyici.");
		app.ek.hakkinda_acik = false;

		app.duzen = Duzen::Fluent;
		kare(app, vec![]);
		let fluent = kare(app, vec![]);
		for ad in ["Kaynak", "Etiket"] { bul(&fluent, ad); }
		app.duzen = duzen;
		app.yerles();
	}

	#[test]
	fn android_yalniz_secilen_belgenin_uzerine_yazar() {
		assert!(android_kopyasi("/data/user/0/x/cache/velnosub-import-91/bölüm 1.ass"));
		assert!(!android_kopyasi("/data/user/0/x/cache/velnosub-altyazi/bölüm.ass"));
		assert!(!android_kopyasi("bölüm.ass"));
	}

	/// Üç video da aynı rengi (200, 60, 60) farklı matris ve aralıkla saklar.
	/// Pay, platformların yuvarlama farkı içindir (Android x86_64'te 4).
	#[test]
	fn video_renkleri_kendi_matrisiyle_cozulur() {
		extern "C" fn iptal_yok(_: *const std::ffi::c_void) -> c_int { 0 }
		let _sira = belge_sirasi();
		let kok = test_koku();
		drop(GridApp::new(None, None));
		let renkler = ["bt601.mp4", "bt709.mp4", "tam-aralik.mp4"].map(|ad| {
			let yol = CString::new(kok.join("velnosub-ui/testdata").join(ad).to_str().unwrap()).unwrap();
			let kol = unsafe { velnosub_ui_open_video(yol.as_ptr(), iptal_yok, std::ptr::null()) };
			assert!(kol >= 0, "{ad}: {}", last_error());
			let bgra = video_kare(kol, 0, 64, 64).unwrap();
			unsafe { velnosub_abi_video_close(kol) };
			let orta = (32 * 64 + 32) * 4;
			(ad, [bgra[orta + 2], bgra[orta + 1], bgra[orta]])
		});
		assert!(renkler.iter().all(|(_, renk)| renk.iter().zip([200u8, 60, 60]).all(|(&bulunan, beklenen)| bulunan.abs_diff(beklenen) <= 5)), "{renkler:?}");
	}

	#[test]
	fn metin_duzenlenince_onizleme_yenilenir() {
		let _sira = belge_sirasi();
		let kok = test_koku();
		let yol = kok.join("tools/cross/apk-ui/seed/karaskel-dene.ass").to_str().unwrap().to_string();
		let ctx = egui::Context::default();
		let mut app = GridApp::new(Some(yol), None);
		let h = app.handle.unwrap();
		app.oniz_hazirla(&ctx, h, 64, 36, false);
		let ilk = app.oniz.nesil;
		app.oniz_hazirla(&ctx, h, 64, 36, false);
		assert_eq!(app.oniz.nesil, ilk, "değişmeyen belge yeniden açılmamalı");
		app.yazlari_uygula(vec![Yazi::MetinVal(0, "yeni".into())]);
		app.oniz_hazirla(&ctx, h, 64, 36, false);
		assert_eq!(app.oniz.nesil, ilk, "yazarken kısa duraklama beklenmeli");
		std::thread::sleep(std::time::Duration::from_millis(130));
		app.oniz_hazirla(&ctx, h, 64, 36, false);
		assert_ne!(app.oniz.nesil, ilk);
	}

	/// Mobil düzenin her sekmesini telefon boyutunda çizip egui kimlik çakışmalarını
	/// ve ekrandan taşan yazıları toplar. `VELNOSUB_TARA=1 cargo test mobil_tarama -- --ignored --nocapture`
	#[test]
	#[ignore = "elle tarama"]
	fn mobil_tarama() {
		let _sira = belge_sirasi();
		let root = test_koku();
		let source = root.join("tools/cross/apk-ui/seed/karaskel-dene.ass");
		let mut app = GridApp::new(Some(source.to_str().unwrap().into()), None);
		app.duzen = Duzen::Mobil;
		let ctx = egui::Context::default();
		for (genislik, yukseklik) in [(514.0, 1100.0), (514.0, 520.0), (360.0, 700.0)] {
			for (ad, sekme) in [("duzenle", Sekme::Altyazi), ("zamanla", Sekme::Zamanlama), ("dizgi", Sekme::Dizgi), ("ayarlar", Sekme::Ayarlar)] {
				app.aktif = sekme;
				app.secili = Some(0);
				let ekran = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(genislik, yukseklik));
				let mut bulgular = std::collections::BTreeSet::new();
				for _ in 0..4 {
					let mut cikti = ctx.run_ui(egui::RawInput { screen_rect: Some(ekran), ..Default::default() }, |ui| app.mobil_cerceve(ui));
					cikti.textures_delta.clear();
					bulgular.clear();
					fn gez(sekil: &egui::Shape, kirp: egui::Rect, ekran: egui::Rect, bulgular: &mut std::collections::BTreeSet<String>) {
						match sekil {
							egui::Shape::Vec(liste) => for alt in liste { gez(alt, kirp, ekran, bulgular) },
							egui::Shape::Text(yazi) => {
								let metin = yazi.galley.text();
								let alan = yazi.galley.rect.translate(yazi.pos.to_vec2());
								if metin.contains("use of") || metin.contains("ID") && metin.contains("First") { bulgular.insert(format!("ÇAKIŞMA {metin} {alan:?}")); }
								if alan.right() > ekran.right() + 1.0 && kirp.right() >= ekran.right() - 1.0 && alan.intersects(kirp) {
									bulgular.insert(format!("TAŞMA {:?} sağ={:.0}", metin.chars().take(30).collect::<String>(), alan.right()));
								}
							}
							_ => (),
						}
					}
					for k in &cikti.shapes { gez(&k.shape, k.clip_rect, ekran, &mut bulgular); }
				}
				for b in bulgular { eprintln!("{genislik}x{yukseklik} {ad}: {b}"); }
			}
		}
		// Pencere açan komutlar (işletim sistemi dosya seçicisi açanlar dışarıda).
		for kimlik in ["subtitle/open/autosave", "tool/export", "subtitle/properties", "subtitle/attachment", "tool/font_collector",
			"subtitle/find", "edit/font", "edit/color/primary", "tool/line/select", "tool/style/manager", "tool/style/assistant",
			"tool/translation_assistant", "tool/assdraw", "subtitle/spellcheck", "tool/resampleres", "tool/time/postprocess",
			"audio/karaoke", "tool/time/kanji", "video/open/dummy", "am/manager", "app/options", "app/hotkeys", "app/log", "app/about"] {
			for (genislik, yukseklik) in [(514.0, 1100.0), (360.0, 700.0)] {
				let ctx = egui::Context::default();
				let mut app = GridApp::new(Some(source.to_str().unwrap().into()), None);
				app.duzen = Duzen::Mobil;
				app.secili = Some(0);
				let ekran = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(genislik, yukseklik));
				let komut = komutlar::KOMUTLAR.iter().find(|k| k.kimlik == kimlik).unwrap();
				let mut bulgular = std::collections::BTreeSet::new();
				for kare in 0..5 {
					let mut cikti = ctx.run_ui(egui::RawInput { screen_rect: Some(ekran), ..Default::default() }, |ui| {
						if kare == 1 { let c = ui.ctx().clone(); app.komut_calistir(komut, &c); }
						app.mobil_cerceve(ui);
					});
					cikti.textures_delta.clear();
					if kare == 4 {
						for alan in ctx.memory(|m| m.layer_ids().filter(|k| matches!(k.order, egui::Order::Middle | egui::Order::Foreground) && m.areas().is_visible(k)).filter_map(|k| m.area_rect(k.id)).collect::<Vec<_>>()) {
							if alan.right() > genislik + 1.0 || alan.bottom() > yukseklik + 1.0 || alan.left() < -1.0 || alan.top() < -1.0 {
								bulgular.insert(format!("PENCERE ekran dışında {alan:?}"));
							}
						}
						fn say(s: &egui::Shape, n: &mut std::collections::BTreeSet<String>) {
							match s {
								egui::Shape::Vec(l) => for a in l { say(a, n) },
								egui::Shape::Text(t) if t.galley.text().contains("use of") => { n.insert(format!("ÇAKIŞMA {}", t.galley.text())); }
								_ => (),
							}
						}
						for k in &cikti.shapes { say(&k.shape, &mut bulgular); }
					}
				}
				for b in bulgular { eprintln!("{genislik}x{yukseklik} {kimlik}: {b}"); } let n = ctx.memory(|m| m.layer_ids().filter(|k| k.order != egui::Order::Background && m.areas().is_visible(k)).count()); if n == 0 { eprintln!("PENCERE açılmadı {kimlik} {}", app.note); }
			}
		}
	}

	#[test]
	fn belge_gecmisi_ve_basarisiz_acma() {
		let _sira = belge_sirasi();
		let root = test_koku();
		let source = root.join("tools/cross/apk-ui/seed/karaskel-dene.ass");
		let source = source.to_str().unwrap();
		let mut app = GridApp::new(Some(source.into()), None);
		assert_eq!(app.belge_bicimi(), "ass");
		assert!(app.handle.is_some(), "{}", app.note);
		for i in 0..30 {
			assert!(app.an_tut(None), "{}", app.note);
			edit_line(app.handle.unwrap(), 0, &format!("satır {i}")).unwrap();
		}
		app.yerles();
		// Kopya üzerinden düzenleme ve geri alma satırın kimliğini değiştirmez.
		let kimlikler = |app: &GridApp| app.rows.iter().map(|row| row.id).collect::<Vec<_>>();
		let ilk = kimlikler(&app);
		assert!(app.source_rows.contains_key(&ilk[0]));
		assert!(app.apply_document_edit("dene", |h| edit_line(h, 0, "geçici").map_err(|e| e.to_string())), "{}", app.note);
		assert_eq!(kimlikler(&app), ilk);
		app.geri_al();
		assert_eq!(kimlikler(&app), ilk);
		masaustu_menuleri(&mut app);
		assert!(app.load("bu-dosya-yok.ass").is_err());
		assert_eq!(app.rows[0].text, "satır 29");
		for i in (5..29).rev() {
			app.geri_al();
			assert_eq!(app.rows[0].text, format!("satır {i}"));
		}
		for i in 6..30 {
			app.ileri_al();
			assert_eq!(app.rows[0].text, format!("satır {i}"));
		}
		assert_eq!(app.path.as_deref(), Some(source));
		app.secili = Some(0);
		let count = app.rows.len();
		let original_margins = app.rows[0].kenarlar;
		let margins = [12, 34, 56];
		app.yazlari_uygula(vec![Yazi::Kenarlar(0, margins)]);
		assert_eq!(app.rows[0].kenarlar, margins);
		app.satir_ekle_tetik(true);
		assert_eq!(app.rows.len(), count + 1);
		assert_eq!(app.rows[0].text, app.rows[1].text);
		assert_eq!(app.rows[1].kenarlar, margins);
		app.geri_al();
		assert_eq!(app.rows.len(), count);
		assert_eq!(app.rows[0].kenarlar, margins);
		app.geri_al();
		assert_eq!(app.rows[0].kenarlar, original_margins);
		app.ileri_al();
		assert_eq!(app.rows[0].kenarlar, margins);
		let cik = std::env::temp_dir().join(format!("velnosub-test-{}", std::process::id()));
		std::fs::create_dir(&cik).unwrap();
		let invalid = cik.join("invalid.srt");
		std::fs::write(&invalid, "1\nnot a timestamp\nBroken\n").unwrap();
		assert!(app.load(invalid.to_str().unwrap()).is_err());
		assert_eq!(app.path.as_deref(), Some(source));
		assert_eq!(app.rows[0].text, "satır 29");
		let ass = cik.join("duzenlenen.ass");
		assert!(!app.save_to(cik.join("absent").join("broken.ass").to_str().unwrap()));
		assert!(app.belge_degisti());
		assert!(app.save_to(ass.to_str().unwrap()), "{}", app.note);
		assert!(!app.belge_degisti());
		app.yazlari_uygula(vec![Yazi::MetinVal(0, "sonraki düzenleme".into())]);
		assert!(app.belge_degisti());
		app.geri_al();
		assert!(!app.belge_degisti());
		app.ileri_al();
		assert!(app.belge_degisti());
		app.geri_al();
		app.yazlari_uygula(vec![Yazi::MetinVal(0, "yeni düzenleme".into())]);
		app.ileri_al();
		assert_eq!(app.rows[0].text, "yeni düzenleme");
		assert!(app.belge_degisti());
		app.load(ass.to_str().unwrap()).unwrap();
		assert_eq!(app.rows[0].text, "satır 29");
		assert_eq!(app.rows[0].kenarlar, margins);
		let srt = cik.join("ornek.srt");
		std::fs::write(&srt, "1\n00:00:00,500 --> 00:00:01,000\n<i>İlk</i> satır\n\n").unwrap();
		app.load(srt.to_str().unwrap()).unwrap();
		assert_eq!(app.belge_bicimi(), "srt");
		let original = app.rows[0].text.clone();
		app.open_translation();
		let mut translation = app.translation.take().unwrap();
		translation.drafts.insert((0, 0), "First".into());
		assert!(app.apply_translation(&translation), "{}", app.note);
		assert_eq!(app.rows[0].text, r"{\i1}First{\i} satır");
		app.geri_al();
		assert_eq!(app.rows[0].text, original);
		assert!(app.an_tut(None));
		edit_line(app.handle.unwrap(), 0, "SRT düzenlendi").unwrap();
		let srt_cik = cik.join("duzenlenen.srt");
		assert!(app.save_to(srt_cik.to_str().unwrap()), "{}", app.note);
		app.load(srt_cik.to_str().unwrap()).unwrap();
		assert_eq!(app.rows[0].text, "SRT düzenlendi");
		app.load(source).unwrap();
		let original: Vec<_> = app.rows.iter().map(|row| row.text.clone()).collect();
		app.multi_select = true;
		app.marked_rows.extend([0, 2]);
		app.satir_ekle_tetik(true);
		assert_eq!(app.rows.len(), original.len() + 2);
		assert_eq!(app.rows[1].text, original[0]);
		assert_eq!(app.rows[4].text, original[2]);
		app.geri_al();
		assert_eq!(app.rows.len(), original.len());
		assert!(!app.belge_degisti());
		assert!(!app.apply_row_batch(vec![0, 2], "test", |handle, row| {
			if row == 0 { return Err("hata".into()); }
			satir_sil(handle, row)
		}));
		assert_eq!(app.rows.len(), original.len());
		assert!(!app.belge_degisti());
		app.multi_select = true;
		app.marked_rows.extend([0, 2]);
		app.secili = Some(0);
		let script = CString::new(r#"
aegisub.register_macro("Read", "", function(subs, selected, active)
	assert(#selected == 2 and active == selected[1])
	assert(aegisub.decode_path("?script"):find("seed", 1, true))
	local path = assert(aegisub.dialog.open("Fixture"))
	local file = assert(io.open(path, "r"))
	file:close()
	for _, index in ipairs(selected) do
		local line = subs[index]
		line.text = "Read ok"
		subs[index] = line
	end
end)
"#).unwrap();
		app.makro_calistir(&script, "Read", Some(source));
		let mut form = app.macro_form.take().unwrap_or_else(|| panic!("file request: {}", app.note));
		form.dialog.alanlar.iter_mut().find(|field| field.ad == "__velnosub_open_file")
			.unwrap().deger = source.into();
		app.submit_macro_form(form, 0);
		assert_eq!(app.rows[0].text, "Read ok", "{}", app.note);
		assert_eq!(app.rows[2].text, "Read ok");
		assert_eq!(app.rows[1].text, original[1]);
		app.geri_al();
		assert_eq!(app.rows[0].text, original[0]);
		assert_eq!(app.rows[2].text, original[2]);
		#[cfg(target_os = "android")]
		{
			let output = app.stage_macro_export("test", "untitled.txt").unwrap();
			std::fs::write(&output, "temp").unwrap();
			assert!(app.stage_macro_export("test", "other.txt").is_err());
			app.macro_export = None;
			assert!(!std::path::Path::new(&output).exists());
		}
		std::fs::remove_dir_all(cik).unwrap();
	}

	/// Ayar döngüsü: dosya yoksa alanlar None kalır ve uygulama varsayılan
	/// Otomatik/koyu ile açılır (seçim sorulmaz), yazım sonra birebir okunur;
	/// bilinmeyen içerik yine varsayılana düşer. Ekransız haberci — derleme
	/// ortamında GUI penceresi açılamaz; çizim kanıtı cihaz/APK bağlamına
	/// kalmıştır.
	#[test]
	fn ayar_dongusu() {
		let yol = std::env::temp_dir()
			.join(format!("velnosub-ui-test{}.json", std::process::id()));
		std::env::set_var("VELNOSUB_UI_JSON", &yol);
		let _ = std::fs::remove_file(&yol);
		let ay = ayar_yukle();
		assert!(
			ay.duzen.is_none() && ay.tema.is_none(),
			"dosya yokken varsayılan Otomatik kullanılır"
		);
		ayar_yaz("mobil", "koyu").expect("ilk yazım");
		let ay = ayar_yukle();
		assert_eq!(ay.duzen.as_deref(), Some("mobil"));
		assert_eq!(ay.tema.as_deref(), Some("koyu"));
		ayar_yaz("masaustu", "acik").expect("düzen+tema yazımı");
		let ay = ayar_yukle();
		assert_eq!(ay.duzen.as_deref(), Some("masaustu"));
		assert_eq!(ay.tema.as_deref(), Some("acik"));
		ayar_yaz("otomatik", "koyu").expect("otomatik yazımı");
		let ay = ayar_yukle();
		assert_eq!(ay.duzen.as_deref(), Some("otomatik"));
		assert_eq!(ay.tema.as_deref(), Some("koyu"));
		std::fs::write(&yol, "{}").unwrap();
		let ay = ayar_yukle();
		assert!(
			ay.duzen.is_none() && ay.tema.is_none(),
			"bilinmeyen içerikte varsayılan Otomatik kullanılır"
		);
		let _ = std::fs::remove_file(&yol);
	}

	/// Denetim 2 — kontrast ölçümü: egui varsayılan soluk metni koyu
	/// zeminde AA'nın (4.5:1) altında kalır; stil_tamir sonrası her iki
	/// temada soluk metin ve hata renginin ölçüleri raporlanır.
	#[test]
	fn kontrast_tamiri_aa_uyumlu() {
		// koyu tema: tamir ÖNCESİ gerçek değer (beklenti: 4.5 altı → ihlal)
		let koyu = egui::Style::default();
		let zemin = koyu.visuals.window_fill();
		let once = kontrast(koyu.visuals.weak_text_color(), zemin);
		assert!(once < 4.5, "koyu temada varsayılan soluk metin ihlal olmalıydı ({once:.2})");
		// tamir sonrası: >= 4.5 (metin 4.5x gövde boyundan küçük → AA normal metin)
		let mut koyu_t = egui::Style::default();
		stil_tamir(&mut koyu_t, Tema::Koyu);
		let sonra = kontrast(koyu_t.visuals.weak_text_color(), zemin);
		assert!(sonra >= 4.5);
		let zaman_gri = kontrast(egui::Color32::from_gray(170), zemin);
		assert!(zaman_gri >= 4.5);
		let hata = kontrast(egui::Color32::from_rgb(220, 120, 90), zemin);
		assert!(hata >= 4.5);
		// açık tema: tamir devrede olmalı (varsayılan kalabilir ama garanti sabit)
		let mut acik = egui::Style { visuals: egui::Visuals::light(), ..Default::default() };
		let acik_zemin = acik.visuals.window_fill();
		stil_tamir(&mut acik, Tema::Acik);
		let acik_sonra = kontrast(acik.visuals.weak_text_color(), acik_zemin);
		assert!(acik_sonra >= 4.5);
		println!(
			"kontrast ölçüleri: koyu-önce={once:.2} (ihlal) koyu-sonra={sonra:.2} zaman-gri={zaman_gri:.2} hata={hata:.2} açık-tamir={acik_sonra:.2}"
		);
	}

	#[test]
	fn typeset_sayi_ve_aci() {
		assert_eq!(sayilar_al("(10,20.5)"), vec![10.0, 20.5]);
		assert_eq!(sayilar_al("m 0 0 l 10 10"), vec![0.0, 0.0, 10.0, 10.0]);
		assert_eq!(aci_derece(370.0), 10.0);
		assert_eq!(aci_derece(-190.0), 170.0);
		assert_eq!(aci_derece(180.0), 180.0);
	}

	#[test]
	fn typeset_alfa_siniri() {
		let (w, h) = (5usize, 4usize);
		let mut d = vec![0u8; w * h * 4];
		for (x, y) in [(1usize, 1usize), (3usize, 2usize)] {
			let i = (y * w + x) * 4;
			d[i + 3] = 255;
		}
		let bb = alfa_bbox(&d, w, h, 4).expect("alfa sınırı");
		assert_eq!(bb.min, egui::pos2(1.0, 1.0));
		assert_eq!(bb.max, egui::pos2(4.0, 3.0));
		assert!(alfa_bbox(&vec![0u8; w * h * 4], w, h, 4).is_none());
	}

	#[test]
	fn typeset_hiza_ankrajlari() {
		let bb = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(100.0, 50.0));
		assert_eq!(hiza_ankraj(bb, 2), egui::pos2(60.0, 70.0));
		assert_eq!(hiza_ankraj(bb, 5), egui::pos2(60.0, 45.0));
		assert_eq!(hiza_ankraj(bb, 7), egui::pos2(10.0, 20.0));
		assert_eq!(hiza_ankraj(bb, 9), egui::pos2(110.0, 20.0));
	}

	#[test]
	fn typeset_donusumu() {
		let p = egui::pos2(20.0, 20.0);
		let pivot = egui::pos2(10.0, 10.0);
		let q = ts_donusum(p, pivot, 2.0, 0.0, egui::vec2(3.0, 4.0));
		assert!((q.x - 33.0).abs() < 0.01 && (q.y - 34.0).abs() < 0.01);
		let r = ts_donusum(
			egui::pos2(20.0, 10.0),
			pivot,
			1.0,
			std::f32::consts::FRAC_PI_2,
			egui::Vec2::ZERO,
		);
		assert!((r.x - 10.0).abs() < 0.01 && (r.y - 20.0).abs() < 0.01);
	}

	#[test]
	fn typeset_clip_dikdortgen_gidis_donus() {
		let m = "{\\pos(10,20)\\clip(110,220,10,20)}A";
		let (r, ic) = clip_dik_oku(m).unwrap().unwrap();
		assert_eq!(r, (10.0, 20.0, 110.0, 220.0));
		assert!(!ic);
		let m = clip_dik_yaz(m, (0.0, 1.0, 100.0, 101.0), true);
		let (r, ic) = clip_dik_oku(&m).unwrap().unwrap();
		assert_eq!(r, (0.0, 1.0, 100.0, 101.0));
		assert!(ic);
		assert!(m.contains("\\iclip(0.0,1.0,100.0,101.0)"));
		assert!(!m.contains("\\clip("));
		assert!(clip_dik_yaz("{\\clip(m 0 0 l 10 0 10 10)}A", (0.0, 0.0, 1.0, 1.0), false)
			.contains("\\clip(0.0,0.0,1.0,1.0)"));
	}

	#[test]
	fn typeset_clip_vektor_gidis_donus() {
		let m = "{\\pos(10,20)}A";
		let pts = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 50.0)];
		let m = clip_vektor_yaz(m, &pts, false);
		let (okunan, ic) = clip_vektor_oku(&m).unwrap();
		assert_eq!(okunan, pts);
		assert!(!ic);
		let m = clip_vektor_yaz(&m, &pts, true);
		let (okunan, ic) = clip_vektor_oku(&m).unwrap();
		assert_eq!(okunan, pts);
		assert!(ic);
		assert!(!m.contains("\\clip(m"));
	}

	#[test]
	fn typeset_xy_ve_kenar_mesafesi() {
		let m = xy_yaz("{\\pos(10,20)}A", 370.0, -190.0);
		assert!(m.contains("\\frx10.0"));
		assert!(m.contains("\\fry170.0"));
		let d = kenar_mesafe(
			egui::pos2(0.0, 10.0),
			egui::pos2(-10.0, 0.0),
			egui::pos2(10.0, 0.0),
		);
		assert!((d - 10.0).abs() < 0.01);
	}
}
