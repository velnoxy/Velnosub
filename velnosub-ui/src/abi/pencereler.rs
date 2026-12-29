//! Aegisub'ın yardımcı pencereleri ve arka plandaki dosya işleri: otomatik
//! kayıt, yedek, son kullanılanlar, bağlı dosyalar, betikler, yazı tipleri.

use super::ayarlar::{self, metin_al, MetinAl};
use super::komutlar::{abi, metin_kimligi, satir_yaz, KOMUTLAR};
use super::*;
use crate::islemler::{self, Arama, Kat, Satir};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type EkAl = unsafe extern "C" fn(*mut std::ffi::c_void, *const c_char, i64, c_int);

extern "C" {
	fn velnosub_abi_info_get(h: c_int, ad: *const c_char, veri: *mut std::ffi::c_void, al: MetinAl) -> c_int;
	fn velnosub_abi_info_set(h: c_int, ad: *const c_char, deger: *const c_char) -> c_int;
	fn velnosub_abi_project_get(h: c_int, ad: *const c_char, veri: *mut std::ffi::c_void, al: MetinAl) -> c_int;
	fn velnosub_abi_project_set(h: c_int, ad: *const c_char, deger: *const c_char) -> c_int;
	fn velnosub_abi_styles_reorder(h: c_int, sira: *const c_int, adet: c_int) -> c_int;
	fn velnosub_abi_styles_import_script(h: c_int, yol: *const c_char) -> c_int;
	fn velnosub_abi_attachments(h: c_int, veri: *mut std::ffi::c_void, al: EkAl) -> c_int;
	fn velnosub_abi_attachment_delete(h: c_int, sira: c_int) -> c_int;
	fn velnosub_abi_attachment_extract(h: c_int, sira: c_int, yol: *const c_char) -> c_int;
	fn velnosub_abi_attach_file(h: c_int, yol: *const c_char) -> c_int;
	fn velnosub_abi_save_as(h: c_int, yol: *const c_char, kodlama: *const c_char, fps: f64) -> c_int;
	fn velnosub_abi_media_fonts(yol: *const c_char, klasor: *const c_char, veri: *mut std::ffi::c_void, al: MetinAl) -> c_int;
}

pub(super) fn c_metin(metin: &str) -> Result<CString, String> { CString::new(metin).map_err(|hata| hata.to_string()) }

pub(super) fn bilgi_al(h: c_int, ad: &str) -> String {
	let mut deger = String::new();
	if let Ok(ad) = c_metin(ad) {
		unsafe { velnosub_abi_info_get(h, ad.as_ptr(), (&mut deger as *mut String).cast(), metin_al) };
	}
	deger
}

fn bilgi_yaz(h: c_int, ad: &str, deger: &str) -> Result<(), String> {
	let (ad, deger) = (c_metin(ad)?, c_metin(deger)?);
	abi(unsafe { velnosub_abi_info_set(h, ad.as_ptr(), deger.as_ptr()) })
}

fn proje_al(h: c_int, ad: &str) -> String {
	let mut deger = String::new();
	if let Ok(ad) = c_metin(ad) {
		unsafe { velnosub_abi_project_get(h, ad.as_ptr(), (&mut deger as *mut String).cast(), metin_al) };
	}
	deger
}

fn proje_yaz(h: c_int, ad: &str, deger: &str) -> Result<(), String> {
	let (ad, deger) = (c_metin(ad)?, c_metin(deger)?);
	abi(unsafe { velnosub_abi_project_set(h, ad.as_ptr(), deger.as_ptr()) })
}

fn ekleri_al(h: c_int) -> Vec<(String, i64, bool)> {
	unsafe extern "C" fn al(veri: *mut std::ffi::c_void, ad: *const c_char, boy: i64, font: c_int) {
		(*veri.cast::<Vec<(String, i64, bool)>>()).push((CStr::from_ptr(ad).to_string_lossy().into_owned(), boy, font != 0));
	}
	let mut ekler: Vec<(String, i64, bool)> = Vec::new();
	unsafe { velnosub_abi_attachments(h, (&mut ekler as *mut Vec<_>).cast(), al) };
	ekler
}

// ---- durum -----------------------------------------------------------------

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Gorunum { #[default] Tam, VideoAltyazi, SesAltyazi, Altyazi }

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Yapistir { Ekle, Uzerine }

/// Aramanın ve satır seçiminin baktığı alan.
const ALANLAR: [&str; 4] = ["Metin", "Stil", "Oyuncu", "Efekt"];

fn alan_al(satir: &Satir, alan: usize) -> &str {
	match alan { 1 => &satir.stil, 2 => &satir.oyuncu, 3 => &satir.etki, _ => &satir.metin }
}

fn alan_yaz(satir: &mut Satir, alan: usize, deger: String) {
	*match alan { 1 => &mut satir.stil, 2 => &mut satir.oyuncu, 3 => &mut satir.etki, _ => &mut satir.metin } = deger;
}

#[derive(Default)]
pub(super) struct AraAyar { alan: usize, duzenli: bool, harf_duyarli: bool, yorum_atla: bool, etiket_atla: bool, yalniz_secili: bool }

#[derive(Default)]
pub(super) struct KaydirAyar { kareyle: bool, kare: i32, uc: usize, sonrasi: bool, gecmis: Option<Vec<Kaydirma>> }

/// Zaman kaydırma geçmişinin bir satırı; miktar geri kaydırmada eksidir.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Kaydirma { kareyle: bool, miktar: i64, tum: bool, sonrasi: bool, uc: usize }

const UCLAR: [&str; 3] = ["Başlangıç ve bitiş", "Yalnız başlangıç", "Yalnız bitiş"];

impl Kaydirma {
	fn yaz(self) -> String {
		format!("{} {} {} {} {}", u8::from(self.kareyle), self.miktar, u8::from(self.tum), u8::from(self.sonrasi), self.uc)
	}

	fn oku(satir: &str) -> Option<Self> {
		let s: Vec<i64> = satir.split(' ').map(|s| s.parse().ok()).collect::<Option<_>>()?;
		let [kareyle, miktar, tum, sonrasi, uc] = s[..] else { return None };
		Some(Self { kareyle: kareyle == 1, miktar, tum: tum == 1, sonrasi: sonrasi == 1, uc: usize::try_from(uc).ok().filter(|&uc| uc < 3)? })
	}

	fn ad(self) -> String {
		format!("{:+} {} · {} · {}", self.miktar, if self.kareyle { "kare" } else { "ms" },
			if self.tum { "tüm satırlar" } else if self.sonrasi { "seçimden sona" } else { "seçili satırlar" }, UCLAR[self.uc].to_lowercase())
	}
}

fn kaydirma_dosyasi() -> Option<PathBuf> { ayarlar::kullanici_klasoru().map(|klasor| klasor.join("kaydirma-gecmisi.txt")) }

pub(super) struct SecAyar {
	pub acik: bool, metin: String, kip: usize, alan: usize, tersi: bool, harf_duyarli: bool,
	diyalog: bool, yorum: bool, eylem: usize,
}

impl Default for SecAyar {
	fn default() -> Self {
		Self { acik: false, metin: String::new(), kip: 0, alan: 0, tersi: false, harf_duyarli: false, diyalog: true, yorum: false, eylem: 0 }
	}
}

struct DisaAktar { stil_duzelt: bool, bilgi_temizle: bool, hiz: bool, kaynak_fps: f64, video_hizi: bool, hedef_fps: f64, kodlama: &'static str }
struct BosVideo { gen: i32, yuk: i32, fps: String, sure_sn: f64, renk: [u8; 3], desen: bool }
struct RenkSec { satir: usize, secim: std::ops::Range<usize>, sira: u8, renk: Color32 }
struct FontSec { satir: usize, secim: std::ops::Range<usize>, ilk: FontDeger, deger: FontDeger }

#[derive(Clone, PartialEq)]
struct FontDeger { ad: String, boy: f64, kalin: bool, italik: bool, alti_cizili: bool }

/// Videoda sabit renkli bir noktanın göründüğü kare aralığını arar.
struct Hizala { x: i32, y: i32, tolerans: i32, arama: Option<HizaArama> }
struct HizaArama { renk: [u8; 3], bas: i32, son: i32, bas_bitti: bool, son_bitti: bool }

#[derive(Default)]
struct Bagli { video: String, ses: String, zaman: String, ana_kare: String, kare: i32, oran_kipi: i32, oran: f32, olcek: f64 }

impl Bagli {
	/// Açılacak dosya yok mu? `?video` tek başına dosya değildir, videonun sesini gösterir.
	fn bos(&self) -> bool { self.video.is_empty() && (self.ses.is_empty() || self.ses == "?video") }
}

/// Aegisub paritesi için eklenen bütün arayüz durumu.
#[derive(Default)]
pub(super) struct EkDurum {
	pub tercih: ayarlar::Tercihler,
	pub gorunum: Gorunum,
	pub coklu_kip: bool,
	pub capa: Option<usize>,
	/// Listede sürükleyerek seçim: basılan satır, son varılan satır, Ctrl ile mi.
	pub grid_surukle: Option<(usize, usize, bool)>,
	pub gridi_kaydir: bool,
	pub katlar: Vec<Kat>,
	pub gorunur: Vec<usize>,
	pub son_aktif: Option<c_int>,
	/// Menüden istenen yapıştırma ve isteğin düşeceği kare numarası.
	pub yapistir: Option<(Yapistir, u64)>,
	pub uzerine: Option<(Vec<Satir>, [bool; 11])>,
	pub ekler_acik: bool,
	pub ayrinti_acik: bool,
	pub gunluk_acik: bool,
	pub hakkinda_acik: bool,
	pub(super) betik: Option<super::betikler::BetikPenceresi>,
	pub(super) eklenti: super::eklentiler::Eklentiler,
	/// Güncelleme denetiminin gösterilen sonucu ve süren isteği.
	pub guncelleme: Option<String>,
	pub guncelleme_bekleyen: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
	pub ayrik_video: bool,
	pub video_fare: Option<(i32, i32)>,
	pub zaman_yolu: String,
	pub ana_kare_yolu: String,
	pub sec: SecAyar,
	pub kisayol_ara: String,
	/// Video açılınca kendiliğinden başlatılan ses; sesi olmayan video hata saymaz.
	pub ses_sessiz: bool,
	ara: AraAyar,
	kaydir: KaydirAyar,
	pub esanlam: Option<crate::esanlam::Sozluk>,
	esanlam_denendi: bool,
	disa_aktar: Option<DisaAktar>,
	bos_video: Option<BosVideo>,
	renk: Option<RenkSec>,
	font: Option<FontSec>,
	hizala: Option<Hizala>,
	git: Option<(i32, String)>,
	/// Özel en-boy oranı penceresinin metni.
	pub oran: Option<String>,
	pub arti_gizli: bool,
	/// Yakınlaştırılmış videoyu ortalama isteği.
	pub video_ortala: bool,
	ozellik: Option<Vec<(&'static str, &'static str, String)>>,
	stil_asistani: Option<String>,
	kurtarma: Option<Vec<(PathBuf, String)>>,
	/// MKV gibi bir dosyadan altyazı açılıyor: akış seçimi ya da çıkarma.
	pub kapsayici: Option<super::kapsayici::Kapsayici>,
	bagli_soru: Option<Bagli>,
	bagli_sonrasi: Option<Bagli>,
	cozunurluk_soru: bool,
	gunluk: Vec<String>,
	son_not: String,
	son_kullanilan: Option<Vec<String>>,
	oto_kayit: Option<(Instant, u64)>,
	betikler_tarandi: bool,
	sozluk_denendi: bool,
	/// Sağ tıklanan son yanlış sözcük ve önerileri.
	pub oneri: Option<(String, Vec<String>)>,
	/// Düzenleme kutusunda süreler kare numarasıyla gösterilir.
	pub kareyle: bool,
	/// Çizilen çerçeve masaüstü mü (mobil sekmeler değil mi)?
	pub masaustu: bool,
	/// Ses panelinin sürüklenerek verilen yüksekliği.
	pub ses_yuk: Option<f32>,
	/// Masaüstü video bölmesinde görüntünün yanında, üstünde, altında kalan yer.
	pub video_pay: [f32; 3],
	pub video_bolme: egui::Vec2,
	/// Üst alanın yüksekliğini belirleyen son durum: ölçek, istenen yükseklik, tavan.
	pub video_yerlesim: Option<(u16, i32, i32)>,
	/// Ses panelindeki karaoke şeridi ve okunduğu satırın durumu.
	pub karaoke_acik: bool,
	pub karaoke: Option<KaraokeDialog>,
	pub karaoke_anahtari: String,
	/// Açık ASSDraw penceresi.
	pub cizim: Option<Box<super::cizim::CizimPenceresi>>,
}

const BETIK_ALANLARI: [(&str, &str); 7] = [
	("Title", "Başlık"), ("Original Script", "Özgün betik"), ("Original Translation", "Çeviri"),
	("Original Editing", "Düzenleme"), ("Original Timing", "Zamanlama"), ("Synch Point", "Eşleme noktası"),
	("Script Updated By", "Güncelleyen"),
];

const KODLAMALAR: [&str; 8] = ["UTF-8", "UTF-16LE", "UTF-16BE", "Windows-1254", "Windows-1252", "ISO-8859-9", "Shift_JIS", "GB18030"];

/// `24000/1001` ya da `23.976`.
fn fps_coz(metin: &str) -> Option<f64> {
	let fps = match metin.split_once('/') {
		Some((pay, payda)) => pay.trim().parse::<f64>().ok()? / payda.trim().parse::<f64>().ok()?,
		None => metin.trim().replace(',', ".").parse().ok()?,
	};
	(fps.is_finite() && fps > 0.0 && fps <= 1000.0).then_some(fps)
}

/// Yerel takvim yerine UTC damgası; dosya adları sıralanabilir kalır.
fn zaman_damgasi() -> String {
	let sn = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |sure| sure.as_secs()) as i64;
	let (gun, kalan) = (sn.div_euclid(86_400), sn.rem_euclid(86_400));
	// Howard Hinnant'ın gün → takvim dönüşümü.
	let z = gun + 719_468;
	let cag = z.div_euclid(146_097);
	let cag_gunu = z.rem_euclid(146_097);
	let yil = (cag_gunu - cag_gunu / 1460 + cag_gunu / 36_524 - cag_gunu / 146_096) / 365;
	let yil_gunu = cag_gunu - (365 * yil + yil / 4 - yil / 100);
	let ay = (5 * yil_gunu + 2) / 153;
	let gun = yil_gunu - (153 * ay + 2) / 5 + 1;
	let ay = if ay < 10 { ay + 3 } else { ay - 9 };
	let yil = yil + cag * 400 + i64::from(ay <= 2);
	format!("{yil:04}-{ay:02}-{gun:02}-{:02}-{:02}-{:02}", kalan / 3600, kalan / 60 % 60, kalan % 60)
}

impl GridApp {
	// ---- kare başına işler ----

	/// Her karede bir kez: günlük, betikler, satır değişimi, otomatik kayıt.
	pub(super) fn ek_isler(&mut self, ctx: &egui::Context) {
		if !self.ek.betikler_tarandi {
			self.ek.betikler_tarandi = true;
			let not = self.note.clone();
			self.betikleri_tara();
			self.note = not;
		}
		if self.note != self.ek.son_not {
			self.ek.son_not.clone_from(&self.note);
			if !self.note.is_empty() {
				let saat = &zaman_damgasi()[11..];
				self.ek.gunluk.push(format!("{} UTC  {}", saat.replace('-', ":"), self.note));
				if self.ek.gunluk.len() > 500 { self.ek.gunluk.remove(0); }
			}
		}
		self.aktif_satir_degisti(ctx);
		self.otomatik_kaydet(ctx);
		self.hizalama_adimi(ctx);
	}

	fn aktif_satir_degisti(&mut self, ctx: &egui::Context) {
		let aktif = self.secili.and_then(|i| self.rows.get(i)).map(|satir| satir.id);
		if aktif == self.ek.son_aktif { return; }
		let ilk = self.ek.son_aktif.is_none();
		self.ek.son_aktif = aktif;
		if aktif.is_none() { return; }
		if ayarlar::acik("Audio/Auto/Scroll") { self.sesi_satira_kaydir(); }
		let oynuyor = self.video.as_ref().is_some_and(|video| video.oynat);
		if !ilk && !oynuyor && ayarlar::acik("Video/Subtitle Sync") { self.satir_ucuna_git(ctx, true); }
	}

	fn otomatik_kaydet(&mut self, ctx: &egui::Context) {
		if !self.belge_degisti() { self.ek.oto_kayit = None; return; }
		// Android'de `save_path` önbellekteki kopyadır; asıl belge yalnız `kaydet` ile yazılır.
		if !cfg!(target_os = "android") && ayarlar::acik("App/Auto/Save on Every Change") && self.son_an.is_none() {
			if let Some(yol) = self.save_path.clone() { self.save_to(&yol); return; }
		}
		if !ayarlar::acik("App/Auto/Save") { return; }
		let aralik = Duration::from_secs(ayarlar::sayi("App/Auto/Save Every Seconds").max(10) as u64);
		let (zaman, surum) = *self.ek.oto_kayit.get_or_insert_with(|| (Instant::now(), self.saved_revision));
		if surum == self.current_revision { return; }
		let gecen = zaman.elapsed();
		if gecen < aralik { ctx.request_repaint_after(aralik - gecen); return; }
		self.ek.oto_kayit = Some((Instant::now(), self.current_revision));
		let (Some(h), Some(klasor)) = (self.handle, self.yol_coz(&ayarlar::metin("Path/Auto/Save"))) else { return };
		let ad = self.path.as_deref().and_then(|yol| Path::new(yol).file_stem()).and_then(|ad| ad.to_str()).unwrap_or("Adsız").to_owned();
		let sonuc = std::fs::create_dir_all(&klasor).map_err(|hata| hata.to_string()).and_then(|()| {
			let yol = klasor.join(format!("{ad}.{}.AUTOSAVE.ass", zaman_damgasi()));
			write_document(h, &c_metin(&yol.to_string_lossy())?)
		});
		self.note = match sonuc {
			Ok(()) => "Kurtarma kopyası alındı".into(),
			Err(hata) => format!("Kurtarma kopyası alınamadı: {hata}"),
		};
	}

	/// Aegisub yol kısaltmaları. Karşılığı olmayan kısaltmada `None`.
	pub(super) fn yol_coz(&self, metin: &str) -> Option<PathBuf> {
		let ust = |yol: &str| Path::new(yol).parent().map(Path::to_path_buf);
		let ortam = |ad: &str| std::env::var_os(ad).map(PathBuf::from);
		let metin = metin.trim();
		if metin.is_empty() { return None; }
		let Some(kalan) = metin.strip_prefix('?') else { return Some(PathBuf::from(metin)) };
		let (ad, alt) = kalan.split_once(['/', '\\']).unwrap_or((kalan, ""));
		let kok = match ad {
			"user" => ortam("VELNOSUB_USER_DIR"),
			"data" => ortam("VELNOSUB_DATA_DIR"),
			"temp" => ortam("VELNOSUB_CACHE").or_else(|| Some(std::env::temp_dir())),
			"script" => self.path.as_deref().and_then(ust),
			"video" => self.video.as_ref().map(|video| video.yol.as_str()).filter(|yol| !yol.starts_with('?')).and_then(ust),
			"audio" => self.audio.as_ref().and_then(|ses| ust(&ses.path)),
			_ => None,
		}?;
		Some(if alt.is_empty() { kok } else { kok.join(alt) })
	}

	/// Kaydedilecek dosyayı sorar. Yerel seçicisi olmayan platformda
	/// uygulamanın dış klasörüne, var olanı ezmeden yazar.
	pub(super) fn kayit_yolu(&mut self, baslik: &str, ad: &str, uzanti: &str, tur: &str, klasor: Option<PathBuf>) -> Option<String> {
		let klasor = klasor.or_else(|| self.yol_coz("?script"));
		#[cfg(windows)]
		{
			let filtre = format!("{tur} (*.{uzanti})\0*.{uzanti}");
			crate::windows::file_dialog(baslik, &filtre, Some((&format!("{ad}.{uzanti}"), uzanti)), klasor.as_deref())
				.unwrap_or_else(|hata| { self.note = hata; None })
		}
		#[cfg(not(windows))]
		{
			let _ = (baslik, tur);
			let klasor = std::env::var_os("VELNOSUB_EXTDIR").map(PathBuf::from).or(klasor).unwrap_or_else(|| ".".into());
			(1..1000).map(|i| klasor.join(if i == 1 { format!("{ad}.{uzanti}") } else { format!("{ad}-{i}.{uzanti}") }))
				.find(|yol| !yol.exists()).map(|yol| yol.to_string_lossy().into_owned())
		}
	}

	fn klasor_sec(&mut self, baslik: &str) -> Option<PathBuf> {
		#[cfg(windows)]
		{ crate::windows::folder_dialog(baslik).map(PathBuf::from) }
		#[cfg(not(windows))]
		{
			let _ = baslik;
			std::env::var_os("VELNOSUB_EXTDIR").map(PathBuf::from).or_else(|| self.yol_coz("?script"))
		}
	}

	// ---- son kullanılanlar, kurtarma, yedek ----

	fn son_kullanilanlar(&mut self) -> &mut Vec<String> {
		self.ek.son_kullanilan.get_or_insert_with(|| {
			ayarlar::kullanici_klasoru().and_then(|klasor| std::fs::read_to_string(klasor.join("son-kullanilanlar.txt")).ok())
				.map(|icerik| icerik.lines().map(str::to_owned).collect()).unwrap_or_default()
		})
	}

	/// `tur`: altyazi, video, ses, zaman, anakare. Android'de seçici geçici kopya verir; saklanmaz.
	pub(super) fn son_kullanilana_ekle(&mut self, tur: &str, yol: &str) {
		if cfg!(target_os = "android") || yol.starts_with('?') || self.onbellekte(yol) { return; }
		let sinir = ayarlar::sayi("Limits/MRU").clamp(0, 16) as usize;
		let onek = format!("{tur}\t");
		let liste = self.son_kullanilanlar();
		let (mut bu, mut diger): (Vec<String>, Vec<String>) = std::mem::take(liste).into_iter().partition(|oge| oge.starts_with(&onek));
		islemler::son_kullanilan_ekle(&mut bu, &format!("{onek}{yol}"), sinir);
		bu.append(&mut diger);
		let icerik = bu.join("\n");
		*liste = bu;
		if let Some(klasor) = ayarlar::kullanici_klasoru() { let _ = std::fs::write(klasor.join("son-kullanilanlar.txt"), icerik); }
	}

	pub(super) fn onbellekte(&self, yol: &str) -> bool {
		let kok = alt_onbellek_ana();
		!kok.is_empty() && Path::new(yol).starts_with(&kok)
	}

	pub(super) fn son_kullanilan_menusu(&mut self, ui: &mut egui::Ui, tur: &str) {
		let onek = format!("{tur}\t");
		let yollar: Vec<String> = self.son_kullanilanlar().iter().filter_map(|oge| oge.strip_prefix(&onek).map(str::to_owned)).collect();
		ui.add_enabled_ui(!yollar.is_empty(), |ui| ui.menu_button("Son kullanılanlar", |ui| {
			for yol in yollar {
				let ad = Path::new(&yol).file_name().map_or(yol.clone(), |ad| ad.to_string_lossy().into_owned());
				if ui.button(ad).on_hover_text(&yol).clicked() {
					match tur {
						"altyazi" => if let Err(hata) = self.belge_ac(&yol) { self.note = format!("Açılamadı: {hata}"); },
						"video" => self.video_ac(&yol),
						_ => self.ses_ac(&yol),
					}
					ui.close();
				}
			}
		}));
	}

	pub(super) fn yeniden_ac(&mut self) {
		let Some(yol) = self.path.clone() else { self.note = "Bu altyazı henüz bir dosya değil".into(); return };
		if let Err(hata) = self.belge_ac(&yol) { self.note = format!("Açılamadı: {hata}"); }
	}

	pub(super) fn kurtarma_listesi(&mut self) {
		let klasor = self.yol_coz(&ayarlar::metin("Path/Auto/Save"));
		let mut dosyalar: Vec<(PathBuf, String)> = klasor.and_then(|klasor| std::fs::read_dir(klasor).ok()).into_iter().flatten().flatten()
			.map(|oge| oge.path()).filter_map(|yol| {
				let ad = yol.file_name()?.to_str()?.strip_suffix(".AUTOSAVE.ass")?.to_owned();
				Some((yol, ad))
			}).collect();
		// Damga sondadır; en yeni üstte.
		dosyalar.sort_by(|a, b| b.1.rsplit('.').next().cmp(&a.1.rsplit('.').next()));
		self.ek.kurtarma = Some(dosyalar);
	}

	/// Dosya açıldıktan sonra: yedek, son kullanılanlar ve bağlı dosyalar.
	pub(super) fn belge_acildi(&mut self, yol: &str) {
		if self.onbellekte(yol) || cfg!(target_os = "android") { return; }
		self.son_kullanilana_ekle("altyazi", yol);
		// Kapsayıcı yedeklenmez (GB'larca olabilir); video olarak kendisi açılır.
		if self.kapsayici_mi(yol) { return; }
		if ayarlar::acik("App/Auto/Backup") {
			if let Some(klasor) = self.yol_coz(&ayarlar::metin("Path/Auto/Backup")) {
				let kaynak = Path::new(yol);
				let govde = kaynak.file_stem().unwrap_or_default().to_string_lossy();
				let uzanti = kaynak.extension().unwrap_or_default().to_string_lossy();
				let hedef = klasor.join(format!("{govde}.ORIGINAL.{uzanti}"));
				if let Err(hata) = std::fs::create_dir_all(&klasor).and_then(|()| std::fs::copy(kaynak, hedef)) {
					self.ek.gunluk.push(format!("Yedek alınamadı: {hata}"));
				}
			}
		}
		let Some(h) = self.handle else { return };
		if ayarlar::acik("App/Save UI State") {
			if let Some(i) = proje_al(h, "active_row").parse::<usize>().ok().filter(|&i| i > 0 && i < self.rows.len()) {
				self.secim_yap(vec![i], i);
			}
		}
		let taban = kaynak_klasoru(yol);
		let coz = |ad: &str| {
			let deger = proje_al(h, ad);
			let tam = islemler::mutlak_yol(&deger, &taban);
			if tam.starts_with("?dummy") || deger == "?video" || Path::new(&tam).is_file() { tam } else { String::new() }
		};
		let bagli = Bagli {
			video: coz("video"), ses: coz("audio"), zaman: coz("timecodes"), ana_kare: coz("keyframes"),
			kare: proje_al(h, "video_position").parse().unwrap_or(0),
			oran_kipi: proje_al(h, "ar_mode").parse().unwrap_or(0),
			oran: proje_al(h, "ar_value").parse().unwrap_or(0.0),
			olcek: proje_al(h, "video_zoom").parse().unwrap_or(0.0),
		};
		if bagli.bos() { return; }
		let video_ayni = self.video.as_ref().is_some_and(|video| video.yol == bagli.video);
		if video_ayni { return; }
		match ayarlar::sayi("App/Auto/Load Linked Files") {
			1 => self.baglilari_ac(bagli),
			2 => self.ek.bagli_soru = Some(bagli),
			_ => {}
		}
	}

	fn baglilari_ac(&mut self, bagli: Bagli) {
		let ses = if bagli.ses == "?video" { bagli.video.clone() } else { bagli.ses.clone() };
		if !ses.is_empty() && !ses.starts_with('?') { self.ses_ac(&ses); }
		if !bagli.video.is_empty() {
			self.video_ac(&bagli.video);
			self.ek.bagli_sonrasi = Some(bagli);
		}
	}

	/// Video açıldıktan sonra: ses, çözünürlük, bağlı zaman dosyaları ve konum.
	pub(super) fn video_acildi(&mut self, ctx: &egui::Context) {
		let Some((yol, gen, yuk)) = self.video.as_ref().map(|video| (video.yol.clone(), video.w as i32, video.hgt as i32)) else { return };
		self.son_kullanilana_ekle("video", &yol);
		self.ek.zaman_yolu.clear();
		self.ek.ana_kare_yolu.clear();
		self.ek.video_fare = None;
		let sira = ayarlar::sayi("Video/Default Zoom");
		// Ayar varsayılandaysa pencereye sığdır; seçilen yüzdede pano Aegisub gibi videoya göre boyutlanır.
		if sira != 7 {
			if let Some(video) = self.video.as_mut() { video.olcek_yuzdesi = Some(((sira + 1) as f32 * 12.5).round().clamp(13.0, 300.0) as u16); }
		}
		let bagli = self.ek.bagli_sonrasi.take().filter(|bagli| bagli.video == yol);
		let bagli_ses = bagli.as_ref().is_some_and(|bagli| !bagli.ses.is_empty());
		if ayarlar::acik("Video/Open Audio") && !bagli_ses && !yol.starts_with('?')
			&& self.audio.as_ref().is_none_or(|ses| ses.path != yol) {
			self.ses_ac(&yol);
			self.ek.ses_sessiz = true;
		}
		self.cozunurluk_uyarla(gen, yuk);
		if let Some(bagli) = bagli {
			if !bagli.zaman.is_empty() { self.load_video_metadata(&bagli.zaman, true); }
			if !bagli.ana_kare.is_empty() { self.load_video_metadata(&bagli.ana_kare, false); }
			if let Some(video) = self.video.as_mut() {
				video.preview_ratio = match bagli.oran_kipi {
					1 => Some(4.0 / 3.0), 2 => Some(16.0 / 9.0), 3 => Some(2.35),
					4 if bagli.oran > 0.0 => Some(bagli.oran),
					_ => None,
				};
				if bagli.olcek > 0.0 { video.olcek_yuzdesi = Some((bagli.olcek * 100.0).round().clamp(13.0, 300.0) as u16); }
			}
			self.video_git(ctx, bagli.kare);
		}
	}

	fn cozunurluk_uyarla(&mut self, gen: i32, yuk: i32) {
		let Some(h) = self.handle else { return };
		if bilgi_al(h, "PlayResX").is_empty() && bilgi_al(h, "PlayResY").is_empty() {
			let yaz = |h: c_int| -> Result<(), String> {
				bilgi_yaz(h, "PlayResX", &gen.to_string())?;
				bilgi_yaz(h, "PlayResY", &yuk.to_string())
			};
			if self.belge_degisti() || self.path.is_some() {
				self.apply_document_edit("Altyazı çözünürlüğü videodan alındı", yaz);
			} else if yaz(h).is_ok() {
				// Hiç dokunulmamış yeni belge "değişti" sayılmasın.
				self.oniz = Oniz::default();
				unsafe { velnosub_abi_render_close(h) };
			}
			return;
		}
		let Some((bx, by)) = self.script_size() else { return };
		if i64::from(bx) * i64::from(yuk) == i64::from(by) * i64::from(gen) { return; }
		match ayarlar::sayi("Video/Script Resolution Mismatch") {
			1 => self.ek.cozunurluk_soru = true,
			2 => { self.apply_document_edit("Altyazı videoya uyarlandı", |h| abi(unsafe { velnosub_abi_resample(h, gen, yuk, 0) })); }
			_ => {}
		}
	}

	/// Kayıttan önce bağlı dosyaları ve çalışma durumunu belgeye işler.
	pub(super) fn proje_bilgisi_yaz(&mut self, yol: &str) {
		if cfg!(target_os = "android") || !ayarlar::acik("App/Save UI State") { return; }
		let Some(h) = self.handle else { return };
		let taban = kaynak_klasoru(yol);
		let video_yolu = self.video.as_ref().map(|video| video.yol.clone()).unwrap_or_default();
		let ses_yolu = self.audio.as_ref().map(|ses| ses.path.clone()).filter(|yol| !self.onbellekte(yol)).unwrap_or_default();
		let ses = if !ses_yolu.is_empty() && ses_yolu == video_yolu { "?video".into() } else { islemler::goreli_yol(&ses_yolu, &taban) };
		let (kare, oran, olcek) = self.video.as_ref().map_or((0, None, 0.0), |video| {
			(video.frame, video.preview_ratio, video.olcek_yuzdesi.map_or(0.0, |yuzde| f64::from(yuzde) / 100.0))
		});
		let alanlar = [
			("video", islemler::goreli_yol(&video_yolu, &taban)), ("audio", ses),
			("timecodes", islemler::goreli_yol(&self.ek.zaman_yolu, &taban)),
			("keyframes", islemler::goreli_yol(&self.ek.ana_kare_yolu, &taban)),
			("active_row", self.secili.unwrap_or(0).to_string()), ("video_position", kare.to_string()),
			("ar_mode", if oran.is_some() { "4" } else { "0" }.into()), ("ar_value", oran.unwrap_or(0.0).to_string()),
			("video_zoom", olcek.to_string()),
		];
		if let Some(hata) = alanlar.iter().find_map(|(ad, deger)| proje_yaz(h, ad, deger).err()) {
			self.ek.gunluk.push(format!("Çalışma durumu yazılamadı: {hata}"));
		}
	}

	/// Tercih edilen kodlamayla yazar; UTF-8 olağan yolu kullanır.
	pub(super) fn belgeyi_yaz(&self, h: c_int, yol: &CStr) -> Result<(), String> {
		let kodlama = ayarlar::metin("App/Save Charset");
		if kodlama.is_empty() || kodlama.eq_ignore_ascii_case("utf-8") { return write_document(h, yol); }
		let kodlama = c_metin(&kodlama)?;
		abi(unsafe { velnosub_abi_save_as(h, yol.as_ptr(), kodlama.as_ptr(), self.video.as_ref().map_or(0.0, |video| video.fps)) })
	}

	pub(super) fn yeni_pencere(&mut self) {
		if let Err(hata) = std::env::current_exe().and_then(|yol| std::process::Command::new(yol).spawn()) {
			self.note = format!("Yeni pencere açılamadı: {hata}");
		}
	}

	// ---- betikler ve sözlük ----

	pub(super) fn betikleri_tara(&mut self) {
		let klasorler = [std::env::var_os("VELNOSUB_SCRIPT_DIR").map(PathBuf::from),
			std::env::var_os("VELNOSUB_DATA_DIR").map(|yol| PathBuf::from(yol).join("automation/autoload"))];
		let mut yollar: Vec<PathBuf> = klasorler.into_iter().flatten().filter_map(|klasor| std::fs::read_dir(klasor).ok())
			.flatten().flatten().map(|oge| oge.path())
			.filter(|yol| yol.extension().is_some_and(|uzanti| uzanti == "lua" || uzanti == "moon")).collect();
		yollar.sort();
		let pencere = self.lua_window;
		let once = self.lua_scripts.len();
		for yol in yollar {
			self.lua_yukle(&yol.to_string_lossy());
			if self.note.starts_with("Script yüklenemedi") { self.ek.gunluk.push(format!("{}: {}", yol.display(), self.note)); }
		}
		self.lua_window = pencere;
		self.note = format!("{} betik bulundu", self.lua_scripts.len().saturating_sub(once));
	}

	pub(super) fn betikleri_yenile(&mut self) {
		let pencere = self.lua_window;
		let yollar: Vec<String> = self.lua_scripts.keys().cloned().collect();
		for yol in &yollar { self.lua_yukle(yol); }
		self.lua_window = pencere;
		self.note = format!("{} betik yeniden yüklendi", yollar.len());
	}

	/// Yüklü makrolar; betik dosyasına göre gruplanır.
	pub(super) fn makro_menusu(&mut self, ui: &mut egui::Ui) {
		let betikler: Vec<(String, CString, Vec<String>)> = self.lua_scripts.iter()
			.map(|(yol, betik)| (yol.clone(), betik.source.clone(), betik.names.clone())).collect();
		for (yol, kaynak, adlar) in betikler.into_iter().filter(|betik| !betik.2.is_empty()) {
			let baslik = Path::new(&yol).file_stem().map_or(yol.clone(), |ad| ad.to_string_lossy().into_owned());
			ui.menu_button(baslik, |ui| for ad in adlar {
				if ui.button(&ad).clicked() {
					self.makro_calistir(&kaynak, &ad, Some(&yol));
					ui.close();
				}
			});
		}
	}

	pub(super) fn yazim_ac(&mut self) {
		self.spelling_open = true;
		self.sozlugu_yukle();
	}

	fn sozluk_eki() -> Option<PathBuf> { ayarlar::kullanici_klasoru().map(|klasor| klasor.join("sozluk-ek.txt")) }

	/// Kullanıcının eklediği sözcükler yüklenen her sözlüğe katılır.
	pub(super) fn sozluk_ekini_kat(sozluk: &mut spellbook::Dictionary) {
		let ek = Self::sozluk_eki().and_then(|yol| std::fs::read_to_string(yol).ok()).unwrap_or_default();
		for sozcuk in ek.lines().filter(|sozcuk| !sozcuk.is_empty()) { let _ = sozluk.add(sozcuk); }
	}

	pub(super) fn sozluge_ekle(&mut self, sozcuk: &str) {
		use std::io::Write;
		if let Some(sozluk) = self.dictionary.as_mut() { let _ = sozluk.add(sozcuk); }
		let sonuc = Self::sozluk_eki().ok_or_else(|| "kullanıcı klasörü yok".to_owned()).and_then(|yol|
			std::fs::OpenOptions::new().create(true).append(true).open(yol).and_then(|mut dosya| writeln!(dosya, "{sozcuk}")).map_err(|hata| hata.to_string()));
		self.note = match sonuc {
			Ok(()) => format!("“{sozcuk}” sözlüğe eklendi"),
			Err(hata) => format!("“{sozcuk}” yalnız bu oturum için eklendi: {hata}"),
		};
	}

	/// Ayarlardaki sözlüğü bir kez dener; yoksa sessiz kalır.
	pub(super) fn sozlugu_yukle(&mut self) {
		if self.dictionary.is_some() || self.ek.sozluk_denendi { return; }
		self.ek.sozluk_denendi = true;
		let Some(klasor) = self.yol_coz(&ayarlar::metin("Path/Dictionary")) else { return };
		let dil = ayarlar::metin("Tool/Spell Checker/Language");
		let (kural, sozcuk) = (klasor.join(format!("{dil}.aff")), klasor.join(format!("{dil}.dic")));
		if kural.is_file() && sozcuk.is_file() {
			self.dictionary_rules = std::fs::read_to_string(&kural).ok();
			let (acik, not) = (self.spelling_open, std::mem::take(&mut self.note));
			self.load_spelling_file(&sozcuk.to_string_lossy(), false);
			self.spelling_open = acik;
			if self.dictionary.is_some() { self.note = not; }
		}
	}

	fn esanlam_yukle(&mut self, yol: &Path) -> bool {
		let sonuc = std::fs::read(yol).map_err(|hata| hata.to_string()).and_then(|ham| crate::esanlam::Sozluk::oku(&ham));
		match sonuc {
			Ok(sozluk) => { self.ek.esanlam = Some(sozluk); self.note = "Eşanlamlılar sözlüğü yüklendi".into(); true }
			Err(hata) => { self.note = format!("Eşanlamlılar sözlüğü açılamadı: {hata}"); false }
		}
	}

	/// Son seçilen ya da sözlük klasöründeki `th_<dil>.dat` dosyasını bir kez dener.
	pub(super) fn esanlami_dene(&mut self) {
		if self.ek.esanlam.is_some() || std::mem::replace(&mut self.ek.esanlam_denendi, true) { return; }
		let secilen = ayarlar::kullanici_klasoru().and_then(|k| std::fs::read_to_string(k.join("esanlam.txt")).ok()).map(PathBuf::from);
		let hazir = self.yol_coz(&ayarlar::metin("Path/Dictionary")).map(|k| k.join(format!("th_{}.dat", ayarlar::metin("Tool/Thesaurus/Language"))));
		if let Some(yol) = [secilen, hazir].into_iter().flatten().find(|yol| yol.is_file()) {
			let not = std::mem::take(&mut self.note);
			if self.esanlam_yukle(&yol) { self.note = not; }
		}
	}

	/// Dosya seçicinin sonucu; bütün platformlar bu yolu kullanır.
	pub(super) fn secilen_dosya(&mut self, tur: SecimTur, yol: &str) {
		match tur {
			SecimTur::Altyazi => if let Err(hata) = self.belge_ac(yol) { self.note = format!("Açılamadı: {hata}"); },
			SecimTur::Video => self.video_ac(yol),
			SecimTur::Ses => self.ses_ac(yol),
			SecimTur::Lua => self.lua_yukle(yol),
			SecimTur::Font => self.font_ekle(yol),
			SecimTur::Timecodes | SecimTur::Keyframes => self.load_video_metadata(yol, tur == SecimTur::Timecodes),
			SecimTur::DictionaryRules | SecimTur::DictionaryWords => self.load_spelling_file(yol, tur == SecimTur::DictionaryRules),
			SecimTur::StilBetigi => {
				let mut adet = 0;
				if self.apply_document_edit("Stiller içe aktarıldı", |h| {
					let yol = c_metin(yol)?;
					adet = unsafe { velnosub_abi_styles_import_script(h, yol.as_ptr()) };
					abi(adet)
				}) {
					self.load_styles();
					self.note = format!("{adet} stil içe aktarıldı");
				}
			}
			SecimTur::CizimArka => self.cizim_arka_sec(yol),
			SecimTur::EsAnlam => if self.esanlam_yukle(Path::new(yol)) {
				if let Some(kayit) = ayarlar::kullanici_klasoru() { let _ = std::fs::write(kayit.join("esanlam.txt"), yol); }
			},
			SecimTur::Ek => {
				self.apply_document_edit("Dosya eklendi", |h| {
					let yol = c_metin(yol)?;
					abi(unsafe { velnosub_abi_attach_file(h, yol.as_ptr()) })
				});
			}
		}
	}

	// ---- stil sırası ----

	pub(super) fn stil_sira_dugmeleri(&mut self, ui: &mut egui::Ui, sec: &mut usize) {
		let adet = self.stiller.len();
		let mut sira: Vec<usize> = (0..adet).collect();
		let mut yeni_sec = *sec;
		ui.horizontal_wrapped(|ui| {
			if ui.add_enabled(*sec > 0 && *sec < adet, egui::Button::new("Yukarı")).clicked() { sira.swap(*sec, *sec - 1); yeni_sec = *sec - 1; }
			if ui.add_enabled(*sec + 1 < adet, egui::Button::new("Aşağı")).clicked() { sira.swap(*sec, *sec + 1); yeni_sec = *sec + 1; }
			if ui.add_enabled(*sec > 0 && *sec < adet, egui::Button::new("En üste")).clicked() { let i = sira.remove(*sec); sira.insert(0, i); yeni_sec = 0; }
			if ui.add_enabled(adet > 1, egui::Button::new("A-Z sırala")).clicked() {
				sira.sort_by_key(|&i| self.stiller[i].name.to_lowercase());
				yeni_sec = sira.iter().position(|i| i == sec).unwrap_or(0);
			}
			if ui.button("Dosyadan içe aktar…").clicked() { self.tarayici_ac(SecimTur::StilBetigi); }
		});
		if sira.iter().enumerate().all(|(yeni, &eski)| yeni == eski) { return; }
		let c_sira: Vec<c_int> = sira.iter().map(|&i| i as c_int).collect();
		if self.apply_document_edit("Stiller sıralandı", |h| {
			abi(unsafe { velnosub_abi_styles_reorder(h, c_sira.as_ptr(), c_sira.len() as c_int) })
		}) {
			self.load_styles();
			*sec = yeni_sec;
		}
	}

	// ---- pencereleri açanlar ----

	pub(super) fn ozellikleri_ac(&mut self) {
		let Some(h) = self.handle else { return };
		self.ek.ozellik = Some(BETIK_ALANLARI.iter().copied()
			.chain([("PlayResX", "Genişlik"), ("PlayResY", "Yükseklik"), ("YCbCr Matrix", "YCbCr matrisi"),
				("WrapStyle", "Satır kaydırma"), ("ScaledBorderAndShadow", "Kontur ve gölgeyi ölçekle"), ("Collisions", "Çakışma")])
			.map(|(ad, etiket)| (ad, etiket, bilgi_al(h, ad))).collect());
	}

	pub(super) fn disa_aktar_ac(&mut self) {
		let fps = self.video.as_ref().map_or(23.976, |video| video.fps);
		self.ek.disa_aktar = Some(DisaAktar {
			stil_duzelt: false, bilgi_temizle: false, hiz: false, kaynak_fps: fps,
			video_hizi: self.video.is_some(), hedef_fps: fps, kodlama: "UTF-8",
		});
	}

	pub(super) fn bos_video_ac(&mut self) {
		self.ek.bos_video = Some(BosVideo {
			gen: ayarlar::sayi("Video/Dummy/Last/Width").clamp(1, 10_000) as i32,
			yuk: ayarlar::sayi("Video/Dummy/Last/Height").clamp(1, 10_000) as i32,
			fps: ayarlar::metin("Video/Dummy/FPS String"), sure_sn: 1800.0,
			renk: [47, 163, 254], desen: ayarlar::acik("Video/Dummy/Pattern"),
		});
	}

	pub(super) fn git_ac(&mut self) {
		if let Some(video) = &self.video {
			self.ek.git = Some((video.frame, ms_ass(i64::from(video.kare_zamani(video.frame)))));
		}
	}

	pub(super) fn stil_asistani_ac(&mut self) { self.ek.stil_asistani = Some(String::new()); }

	pub(super) fn hizala_ac(&mut self) {
		// Fare konumu betik koordinatındadır; arama video pikseliyle çalışır.
		let (x, y) = match (self.ek.video_fare, &self.video, self.script_size()) {
			(Some((x, y)), Some(video), Some((bx, by))) => (x * video.w as i32 / bx, y * video.hgt as i32 / by),
			(yer, ..) => yer.unwrap_or_default(),
		};
		self.ek.hizala = Some(Hizala { x, y, tolerans: ayarlar::sayi("Tool/Align to Video/Tolerance") as i32, arama: None });
	}

	pub(super) fn renk_ac(&mut self, ctx: &egui::Context, sira: u8) {
		let Some(satir) = self.secili else { return };
		let secim = self.metin_secimi(ctx).unwrap_or(0..0);
		let renk = self.etkin_renk(satir, secim.start, sira);
		self.ek.renk = Some(RenkSec { satir, secim, sira, renk });
	}

	/// `konum`daki (karakter) etiketlerin ve stilin verdiği renk.
	pub(super) fn etkin_renk(&self, satir: usize, konum: usize, sira: u8) -> Color32 {
		let metin = &self.rows[satir].text;
		let stil = self.stil_bul(&self.rows[satir].stil).and_then(|stil| ass_to_color32(match sira {
			1 => &stil.primary, 2 => &stil.secondary, 3 => &stil.outline, _ => &stil.shadow,
		})).unwrap_or(Color32::WHITE);
		let onaltilik = |ad: String| islemler::etiket_degeri(metin, konum, &ad)
			.and_then(|deger| u32::from_str_radix(deger.trim_matches(['&', 'H', 'h']), 16).ok());
		let renk = onaltilik(format!("{sira}c")).map_or([stil.r(), stil.g(), stil.b()], |kod| [kod as u8, (kod >> 8) as u8, (kod >> 16) as u8]);
		let alfa = onaltilik(format!("{sira}a")).or_else(|| onaltilik("alpha".into())).map_or(stil.a(), |kod| 255 - kod as u8);
		Color32::from_rgba_unmultiplied(renk[0], renk[1], renk[2], alfa)
	}

	pub(super) fn yazi_tipi_ac(&mut self, ctx: &egui::Context) {
		let Some(satir) = self.secili else { return };
		let secim = self.metin_secimi(ctx).unwrap_or(0..0);
		let metin = &self.rows[satir].text;
		let stil = self.stil_bul(&self.rows[satir].stil);
		let bayrak = |i: usize| stil.and_then(|stil| stil.flags.split(',').nth(i)).is_some_and(|b| b.trim() == "1");
		let etiket = |ad: &str| islemler::etiket_degeri(metin, secim.start, ad);
		let ilk = FontDeger {
			ad: etiket("fn").or_else(|| stil.map(|stil| stil.font.clone())).unwrap_or_default(),
			boy: etiket("fs").and_then(|deger| deger.parse().ok()).or_else(|| stil.map(|stil| stil.size)).unwrap_or(48.0),
			kalin: etiket("b").map_or(bayrak(0), |deger| deger != "0"),
			italik: etiket("i").map_or(bayrak(1), |deger| deger != "0"),
			alti_cizili: etiket("u").map_or(bayrak(2), |deger| deger != "0"),
		};
		self.ek.font = Some(FontSec { satir, secim, deger: ilk.clone(), ilk });
	}

	// ---- pencereler ----

	pub(super) fn ek_pencereler(&mut self, ctx: &egui::Context) {
		self.tercihler_penceresi(ctx);
		self.ara_penceresi(ctx);
		self.kaydir_penceresi(ctx);
		self.satir_sec_penceresi(ctx);
		self.uzerine_penceresi(ctx);
		self.disa_aktar_penceresi(ctx);
		self.bos_video_penceresi(ctx);
		self.git_penceresi(ctx);
		self.betik_penceresi(ctx);
		self.eklenti_penceresi(ctx);
		self.oran_penceresi(ctx);
		self.renk_penceresi(ctx);
		self.font_penceresi(ctx);
		self.hizala_penceresi(ctx);
		self.betik_ozellikleri(ctx);
		self.stil_asistani(ctx);
		self.ekler_penceresi(ctx);
		self.sorular(ctx);
		self.bilgi_pencereleri(ctx);
		self.ayrik_video_penceresi(ctx);
		self.cizim_penceresi(ctx);
	}

	fn arama_hazirla(&mut self) -> Option<Arama> {
		let ayar = &self.ek.ara;
		match Arama::yeni(&self.ara_metin, ayar.duzenli, ayar.harf_duyarli, ayar.etiket_atla) {
			Ok(arama) => Some(arama),
			Err(hata) => { self.note = hata; None }
		}
	}

	fn aranabilir(&self, i: usize) -> bool {
		!(self.ek.ara.yorum_atla && self.rows[i].yorum) && (!self.ek.ara.yalniz_secili || !self.multi_select || self.marked_rows.contains(&i))
	}

	pub(super) fn ara_ileri(&mut self) {
		if self.ara_metin.is_empty() { self.ara_win = true; return; }
		let Some(arama) = self.arama_hazirla() else { return };
		let adet = self.rows.len();
		let bas = self.secili.unwrap_or(adet.saturating_sub(1));
		let bulunan = (1..=adet).map(|k| (bas + k) % adet)
			.find(|&i| self.aranabilir(i) && arama.var(alan_al(&self.satir_al(i), self.ek.ara.alan)));
		self.note = match bulunan {
			Some(i) => {
				if self.multi_select && self.ek.ara.yalniz_secili { self.secili = Some(i); self.ek.gridi_kaydir = true; } else { self.secim_yap(vec![i], i); }
				format!("Bulundu: satır {}", i + 1)
			}
			None => "Eşleşme bulunamadı".into(),
		};
	}

	fn bul_degistir(&mut self, hepsi: bool) {
		let Some(arama) = self.arama_hazirla() else { return };
		let alan = self.ek.ara.alan;
		let yeni = self.ara_yeni.clone();
		let satirlar: Vec<usize> = if hepsi {
			(0..self.rows.len()).filter(|&i| self.aranabilir(i)).collect()
		} else {
			self.secili.into_iter().collect()
		};
		let mut adet = 0;
		self.satirlari_duzenle(satirlar, "Değiştirildi", |_, satir| {
			if let Some(deger) = arama.degistir(alan_al(satir, alan), &yeni) { alan_yaz(satir, alan, deger); adet += 1; }
		});
		if hepsi { self.note = format!("{adet} satır değiştirildi"); } else { self.ara_ileri(); }
	}

	fn ara_penceresi(&mut self, ctx: &egui::Context) {
		if !self.ara_win { return; }
		let mut acik = true;
		pencere(ctx, "Bul ve değiştir", &mut acik).resizable(false).show(ctx, |ui| {
			egui::Grid::new("ara-alanlari").num_columns(2).show(ui, |ui| {
				ui.label("Aranan");
				let yanit = ui.text_edit_singleline(&mut self.ara_metin);
				ilk_odak(ui, &yanit);
				if yanit.lost_focus() && ui.input(|girdi| girdi.key_pressed(egui::Key::Enter)) { self.ara_ileri(); }
				ui.end_row();
				ui.label("Yenisi");
				ui.text_edit_singleline(&mut self.ara_yeni);
				ui.end_row();
				ui.label("Alan");
				secim_kutusu(ui, "ara-alan", &mut self.ek.ara.alan, &ALANLAR);
				ui.end_row();
			});
			let ayar = &mut self.ek.ara;
			ui.checkbox(&mut ayar.harf_duyarli, "Büyük/küçük harfe duyarlı");
			ui.checkbox(&mut ayar.duzenli, "Düzenli ifade");
			ui.checkbox(&mut ayar.etiket_atla, "Etiketlerin içini atla");
			ui.checkbox(&mut ayar.yorum_atla, "Yorum satırlarını atla");
			ui.add_enabled(self.multi_select, egui::Checkbox::new(&mut ayar.yalniz_secili, "Yalnız seçili satırlar"));
			ui.horizontal(|ui| {
				if ui.button("Sonrakini bul").clicked() { self.ara_ileri(); }
				if ui.button("Değiştir").clicked() { self.bul_degistir(false); }
				if ui.button("Tümünü değiştir").clicked() { self.bul_degistir(true); }
			});
			ui.label(RichText::new(&self.note).weak());
		});
		self.ara_win = acik;
	}

	fn kaydir_penceresi(&mut self, ctx: &egui::Context) {
		if !self.shift_win { return; }
		let mut acik = true;
		pencere(ctx, "Zamanları kaydır", &mut acik).resizable(false).show(ctx, |ui| {
			let ayar = &mut self.ek.kaydir;
			if self.video.is_none() { ayar.kareyle = false; }
			ui.horizontal(|ui| {
				ui.radio_value(&mut ayar.kareyle, false, "Zaman");
				ui.add(egui::DragValue::new(&mut self.shift_ms).range(0..=86_400_000).speed(10.0).suffix(" ms"));
			});
			ui.add_enabled_ui(self.video.is_some(), |ui| ui.horizontal(|ui| {
				ui.radio_value(&mut ayar.kareyle, true, "Kare");
				ui.add(egui::DragValue::new(&mut ayar.kare).range(0..=1_000_000));
			}));
			ui.separator();
			ui.radio_value(&mut self.shift_tum, true, "Tüm satırlar");
			ui.radio_value(&mut self.shift_tum, false, "Seçili satırlar");
			ui.add_enabled(!self.shift_tum, egui::Checkbox::new(&mut ayar.sonrasi, "Seçimden sonraki satırları da"));
			ui.separator();
			secim_kutusu(ui, "kaydir-uc", &mut ayar.uc, &UCLAR);
			ui.horizontal(|ui| {
				if ui.button("Geri kaydır").clicked() { self.zamanlari_kaydir(-1); }
				if ui.button("İleri kaydır").clicked() { self.zamanlari_kaydir(1); }
			});
			let ayar = &mut self.ek.kaydir;
			let gecmis = ayar.gecmis.get_or_insert_with(|| kaydirma_dosyasi().and_then(|yol| std::fs::read_to_string(yol).ok())
				.unwrap_or_default().lines().filter_map(Kaydirma::oku).collect());
			if !gecmis.is_empty() {
				ui.separator();
				let mut sil = false;
				let mut sec = None;
				ui.horizontal(|ui| { ui.label("Geçmiş"); sil = ui.small_button("Temizle").clicked(); });
				ScrollArea::vertical().id_salt("kaydirma-gecmisi").max_height(110.0).show(ui, |ui| for &eski in gecmis.iter() {
					if ui.selectable_label(false, eski.ad()).on_hover_text("Bu değerleri geri yükle").clicked() { sec = Some(eski); }
				});
				if sil {
					gecmis.clear();
					if let Some(yol) = kaydirma_dosyasi() { let _ = std::fs::remove_file(yol); }
				}
				if let Some(eski) = sec {
					(ayar.kareyle, ayar.uc, ayar.sonrasi) = (eski.kareyle, eski.uc, eski.sonrasi);
					self.shift_tum = eski.tum;
					let miktar = eski.miktar.unsigned_abs().min(86_400_000);
					if eski.kareyle { ayar.kare = miktar as i32; } else { self.shift_ms = miktar as _; }
				}
			}
			ui.label(RichText::new(&self.note).weak());
		});
		self.shift_win = acik;
	}

	fn zamanlari_kaydir(&mut self, yon: i64) {
		let secili = self.selected_rows();
		let satirlar: Vec<usize> = match secili.first() {
			_ if self.shift_tum => (0..self.rows.len()).collect(),
			Some(&ilk) if self.ek.kaydir.sonrasi => (ilk..self.rows.len()).collect(),
			_ => secili,
		};
		let (uc, ms, kare) = (self.ek.kaydir.uc, i64::from(self.shift_ms) * yon, self.ek.kaydir.kare * yon as i32);
		let zamanlar: BTreeMap<usize, (i64, i64)> = satirlar.iter().map(|&i| {
			let satir = self.satir_al(i);
			(i, match self.video.as_ref().filter(|_| self.ek.kaydir.kareyle) {
				Some(video) => (video.bas_zamani(video.bas_karesi(satir.bas) + kare), video.bitis_zamani(video.bitis_karesi(satir.son) + kare)),
				None => (satir.bas + ms, satir.son + ms),
			})
		}).collect();
		let tamam = self.satirlari_duzenle(satirlar, "Zamanlar kaydırıldı", |i, satir| {
			if uc != 2 { satir.bas = zamanlar[&i].0; }
			if uc != 1 { satir.son = zamanlar[&i].1; }
		});
		let kareyle = self.ek.kaydir.kareyle;
		let miktar = if kareyle { i64::from(kare) } else { ms };
		if !tamam || miktar == 0 { return; }
		let yeni = Kaydirma { kareyle, miktar, tum: self.shift_tum, sonrasi: self.ek.kaydir.sonrasi, uc };
		let gecmis = self.ek.kaydir.gecmis.get_or_insert_default();
		gecmis.retain(|eski| *eski != yeni);
		gecmis.insert(0, yeni);
		gecmis.truncate(50);
		if let Some(yol) = kaydirma_dosyasi() {
			let metin: Vec<String> = gecmis.iter().map(|k| k.yaz()).collect();
			if let Err(hata) = std::fs::write(yol, metin.join("\n")) { self.note = format!("Kaydırma geçmişi yazılamadı: {hata}"); }
		}
	}

	fn satir_sec_penceresi(&mut self, ctx: &egui::Context) {
		if !self.ek.sec.acik { return; }
		let mut acik = true;
		let mut uygula = false;
		let ayar = &mut self.ek.sec;
		pencere(ctx, "Satır seç", &mut acik).resizable(false).show(ctx, |ui| {
			let yanit = ui.add(TextEdit::singleline(&mut ayar.metin).hint_text("Aranan metin"));
			ilk_odak(ui, &yanit);
			secim_kutusu(ui, "sec-kip", &mut ayar.kip, &["İçeren", "Tam eşleşen", "Düzenli ifadeye uyan"]);
			ui.checkbox(&mut ayar.tersi, "Eşleşmeyenleri seç");
			ui.checkbox(&mut ayar.harf_duyarli, "Büyük/küçük harfe duyarlı");
			ui.horizontal(|ui| { ui.label("Alan"); secim_kutusu(ui, "sec-alan", &mut ayar.alan, &ALANLAR); });
			ui.horizontal(|ui| { ui.checkbox(&mut ayar.diyalog, "Diyaloglar"); ui.checkbox(&mut ayar.yorum, "Yorumlar"); });
			secim_kutusu(ui, "sec-eylem", &mut ayar.eylem, &["Seçimi değiştir", "Seçime ekle", "Seçimden çıkar", "Seçimle kesiştir"]);
			uygula = ui.button("Seç").clicked();
		});
		ayar.acik = acik;
		if !uygula { return; }
		let ayar = &self.ek.sec;
		let arama = match Arama::yeni(&ayar.metin, ayar.kip == 2, ayar.harf_duyarli, false) {
			Ok(arama) => arama,
			Err(hata) => { self.note = hata; return }
		};
		let uyan: std::collections::BTreeSet<usize> = (0..self.rows.len()).filter(|&i| {
			let satir = self.satir_al(i);
			let deger = alan_al(&satir, ayar.alan);
			(if satir.yorum { ayar.yorum } else { ayar.diyalog })
				&& (if ayar.kip == 1 { arama.tam(deger) } else { arama.var(deger) }) != ayar.tersi
		}).collect();
		let eski: std::collections::BTreeSet<usize> = self.selected_rows().into_iter().collect();
		let yeni: Vec<usize> = match ayar.eylem {
			0 => uyan.into_iter().collect(),
			1 => eski.union(&uyan).copied().collect(),
			2 => eski.difference(&uyan).copied().collect(),
			_ => eski.intersection(&uyan).copied().collect(),
		};
		self.note = format!("{} satır seçildi", yeni.len());
		if let Some(&ilk) = yeni.first() { self.secim_yap(yeni, ilk); }
	}

	fn uzerine_penceresi(&mut self, ctx: &egui::Context) {
		let Some((satirlar, mut alanlar)) = self.ek.uzerine.take() else { return };
		let (mut acik, mut uygula) = (true, false);
		pencere(ctx, "Üzerine yapıştır", &mut acik).resizable(false).show(ctx, |ui| {
			ui.label(format!("Panodaki {} satırdan alınacak alanlar", satirlar.len()));
			for (secili, ad) in alanlar.iter_mut().zip(islemler::UZERINE_ALANLAR) { ui.checkbox(secili, ad); }
			ui.horizontal(|ui| {
				if ui.button("Tümü").clicked() { alanlar = [true; 11]; }
				if ui.button("Zamanlar").clicked() { alanlar = [false; 11]; alanlar[2] = true; alanlar[3] = true; }
				if ui.button("Metin").clicked() { alanlar = [false; 11]; alanlar[10] = true; }
			});
			uygula = ui.add_enabled(alanlar.contains(&true), egui::Button::new("Yapıştır")).clicked();
		});
		if uygula {
			let kayit: Vec<&str> = alanlar.iter().map(|&alan| if alan { "1" } else { "0" }).collect();
			if let Err(hata) = ayarlar::yaz("Tool/Paste Lines Over/Fields", &kayit.join("\n")).and_then(|()| ayarlar::kaydet()) {
				self.ek.gunluk.push(hata);
			}
			self.uzerine_yapistir(&satirlar, &alanlar);
		} else if acik {
			self.ek.uzerine = Some((satirlar, alanlar));
		}
	}

	fn disa_aktar_penceresi(&mut self, ctx: &egui::Context) {
		let Some(mut ayar) = self.ek.disa_aktar.take() else { return };
		let (mut acik, mut bicim) = (true, None);
		pencere(ctx, "Dışa aktar", &mut acik).resizable(false).show(ctx, |ui| {
			ui.label(RichText::new("Dönüşümler").strong());
			ui.checkbox(&mut ayar.stil_duzelt, "Bulunmayan stilleri Default yap");
			ui.checkbox(&mut ayar.bilgi_temizle, "Betik bilgilerini temizle");
			ui.checkbox(&mut ayar.hiz, "Kare hızını dönüştür");
			ui.add_enabled_ui(ayar.hiz, |ui| {
				if self.video.is_some() { ui.checkbox(&mut ayar.video_hizi, "Kaynak: açık videonun kare zamanları"); } else { ayar.video_hizi = false; }
				ui.horizontal(|ui| {
					ui.label("Kaynak");
					ui.add_enabled(!ayar.video_hizi, egui::DragValue::new(&mut ayar.kaynak_fps).range(1.0..=1000.0).max_decimals(6));
					ui.label("Hedef");
					ui.add(egui::DragValue::new(&mut ayar.hedef_fps).range(1.0..=1000.0).max_decimals(6));
				});
				if ui.button("Yönü değiştir").clicked() {
					ayar.video_hizi = false;
					std::mem::swap(&mut ayar.kaynak_fps, &mut ayar.hedef_fps);
				}
			});
			ui.horizontal(|ui| {
				ui.label("Kodlama");
				egui::ComboBox::from_id_salt("disa-kodlama").selected_text(ayar.kodlama).show_ui(ui, |ui| {
					for kodlama in KODLAMALAR { ui.selectable_value(&mut ayar.kodlama, kodlama, kodlama); }
				});
			});
			ui.separator();
			if self.video.is_none() && !ayar.hiz {
				ui.label(RichText::new("Video açık değilken MicroDVD, Encore ve TranStation 23.976 FPS ile yazılır.").weak());
			}
			ui.horizontal_wrapped(|ui| {
				for (ad, uzanti) in [("ASS", "ass"), ("SRT", "srt"), ("MicroDVD", "sub"),
					("Adobe Encore", "encore.txt"), ("TranStation", "transtation.txt"), ("Düz metin", "txt")] {
					if ui.button(format!("{ad}…")).clicked() { bicim = Some((ad, uzanti)); }
				}
			});
		});
		if let Some((ad, uzanti)) = bicim { self.disa_aktar(&ayar, ad, uzanti); }
		if acik { self.ek.disa_aktar = Some(ayar); }
	}

	fn disa_aktar(&mut self, ayar: &DisaAktar, tur: &str, uzanti: &str) {
		let Some(h) = self.handle else { return };
		let ad = self.path.as_deref().and_then(|yol| Path::new(yol).file_stem()).and_then(|ad| ad.to_str()).unwrap_or("altyazi").to_owned();
		let Some(yol) = self.kayit_yolu("Dışa aktar", &format!("{ad}-disa-aktarim"), uzanti, tur, None) else { return };
		let kopya = unsafe { velnosub_abi_snapshot(h) };
		if kopya < 0 { self.note = last_error(); return; }
		let cevir = |ms: i64| -> i64 {
			let kare = match self.video.as_ref().filter(|_| ayar.video_hizi) {
				Some(video) => {
					let kare = video.zamandaki_kare(ms);
					let (bas, son) = (f64::from(video.kare_zamani(kare)), f64::from(video.kare_zamani(kare + 1)));
					let sure = if son > bas { son - bas } else { 1000.0 / ayar.kaynak_fps };
					f64::from(kare) + (ms as f64 - bas) / sure
				}
				None => ms as f64 * ayar.kaynak_fps / 1000.0,
			};
			(kare * 1000.0 / ayar.hedef_fps).round() as i64
		};
		let sonuc = (|| -> Result<(), String> {
			for i in 0..self.rows.len() {
				let eski = self.satir_al(i);
				let mut satir = eski.clone();
				if ayar.stil_duzelt && self.stil_bul(&satir.stil).is_none() { satir.stil = "Default".into(); }
				if ayar.hiz { islemler::zamani_donustur(&mut satir, &cevir); }
				if satir != eski { satir_yaz(kopya, i, &satir)?; }
			}
			if ayar.bilgi_temizle {
				for (alan, _) in BETIK_ALANLARI.iter().skip(1) { bilgi_yaz(kopya, alan, "")?; }
			}
			let (c_yol, kodlama) = (c_metin(&yol)?, c_metin(ayar.kodlama)?);
			let fps = if ayar.hiz { ayar.hedef_fps } else { self.video.as_ref().map_or(0.0, |video| video.fps) };
			abi(unsafe { velnosub_abi_save_as(kopya, c_yol.as_ptr(), kodlama.as_ptr(), fps) })
		})();
		unsafe { velnosub_abi_close(kopya) };
		self.note = match sonuc {
			Ok(()) => format!("Dışa aktarıldı: {yol}"),
			Err(hata) => format!("Dışa aktarılamadı: {hata}"),
		};
	}

	fn bos_video_penceresi(&mut self, ctx: &egui::Context) {
		let Some(mut ayar) = self.ek.bos_video.take() else { return };
		let (mut acik, mut ac) = (true, false);
		pencere(ctx, "Boş video", &mut acik).resizable(false).show(ctx, |ui| {
			ui.horizontal_wrapped(|ui| for (gen, yuk) in [(1280, 720), (1920, 1080), (3840, 2160), (640, 480)] {
				if ui.selectable_label((ayar.gen, ayar.yuk) == (gen, yuk), format!("{gen}×{yuk}")).clicked() { (ayar.gen, ayar.yuk) = (gen, yuk); }
			});
			ui.horizontal(|ui| {
				ui.add(egui::DragValue::new(&mut ayar.gen).range(1..=10_000));
				ui.label("×");
				ui.add(egui::DragValue::new(&mut ayar.yuk).range(1..=10_000));
			});
			ui.horizontal(|ui| { ui.label("Kare hızı"); ui.add(TextEdit::singleline(&mut ayar.fps).desired_width(100.0)); });
			ui.horizontal(|ui| { ui.label("Süre"); ui.add(egui::DragValue::new(&mut ayar.sure_sn).range(1.0..=86_400.0).suffix(" sn")); });
			ui.horizontal(|ui| { ui.label("Renk"); ui.color_edit_button_srgb(&mut ayar.renk); });
			ui.checkbox(&mut ayar.desen, "Dama deseni");
			let gecerli = fps_coz(&ayar.fps).is_some();
			if !gecerli { ui.label("Kare hızını 23.976 ya da 24000/1001 gibi yaz."); }
			ac = ui.add_enabled(gecerli, egui::Button::new("Aç")).clicked();
		});
		if let Some(fps) = fps_coz(&ayar.fps).filter(|_| ac) {
			let kareler = (ayar.sure_sn * fps).round().max(1.0) as i64;
			let [r, g, b] = ayar.renk;
			for (ad, deger) in [("Video/Dummy/Last/Width", ayar.gen.to_string()), ("Video/Dummy/Last/Height", ayar.yuk.to_string()),
				("Video/Dummy/FPS String", ayar.fps.trim().to_owned()), ("Video/Dummy/Pattern", u8::from(ayar.desen).to_string())] {
				let _ = ayarlar::yaz(ad, &deger); // yalnız son kullanılan değer; açılışı engellemez
			}
			let _ = ayarlar::kaydet();
			self.video_ac(&format!("?dummy:{}:{kareler}:{}:{}:{r}:{g}:{b}:{}", ayar.fps.trim(), ayar.gen, ayar.yuk, if ayar.desen { "c" } else { "" }));
		} else if acik {
			self.ek.bos_video = Some(ayar);
		}
	}

	fn git_penceresi(&mut self, ctx: &egui::Context) {
		let Some((mut kare, mut saat)) = self.ek.git.take() else { return };
		let Some(video) = &self.video else { return };
		let (mut acik, mut git) = (true, false);
		pencere(ctx, "Git", &mut acik).resizable(false).show(ctx, |ui| {
			ui.horizontal(|ui| {
				ui.label("Kare");
				if ui.add(egui::DragValue::new(&mut kare).range(0..=video.kareler - 1)).changed() { saat = ms_ass(i64::from(video.kare_zamani(kare))); }
			});
			ui.horizontal(|ui| {
				ui.label("Zaman");
				let yanit = ui.add(TextEdit::singleline(&mut saat).desired_width(110.0));
				if yanit.changed() { if let Some(ms) = islemler::saat_coz(&saat) { kare = video.zamandaki_kare(ms + 9); } }
				git = yanit.lost_focus() && ui.input(|girdi| girdi.key_pressed(egui::Key::Enter));
			});
			git |= ui.button("Git").clicked();
		});
		if git {
			self.stop_timeline_playback();
			self.video_git(ctx, kare);
		} else if acik {
			self.ek.git = Some((kare, saat));
		}
	}

	fn renk_penceresi(&mut self, ctx: &egui::Context) {
		let Some(mut sec) = self.ek.renk.take() else { return };
		if self.secili != Some(sec.satir) { return; }
		let (mut acik, mut uygula, mut damlalik) = (true, false, false);
		let baslik = ["Ana renk", "İkincil renk", "Kontur rengi", "Gölge rengi"][usize::from(sec.sira) - 1];
		if escape_kapatir(ctx, egui::Id::unique("renk-sec")) { acik = false; }
		egui::Window::new(baslik).id(egui::Id::unique("renk-sec")).open(&mut acik).resizable(false).show(ctx, |ui| {
			egui::color_picker::color_picker_color32(ui, &mut sec.renk, egui::color_picker::Alpha::OnlyBlend);
			ui.horizontal(|ui| {
				uygula = ui.button("Uygula").clicked();
				damlalik = ui.add_enabled(self.video.is_some() && self.ek.video_fare.is_some(), egui::Button::new("Videodan al"))
					.on_hover_text("Farenin video üzerinde son durduğu noktanın rengi").clicked();
			});
		});
		if damlalik {
			if let (Some(video), Some((x, y)), Some((bx, by))) = (&self.video, self.ek.video_fare, self.script_size()) {
				let (px, py) = (x * video.w as i32 / bx.max(1), y * video.hgt as i32 / by.max(1));
				match video.piksel(video.frame, px, py) {
					Ok([r, g, b]) => sec.renk = Color32::from_rgb(r, g, b),
					Err(hata) => self.note = hata,
				}
			}
		}
		if uygula {
			let [r, g, b, a] = sec.renk.to_srgba_unmultiplied();
			let (sira, secim) = (sec.sira, sec.secim.clone());
			self.satirlari_duzenle(vec![sec.satir], "Renk değişti", |_, satir| {
				let renk = format!("&H{b:02X}{g:02X}{r:02X}&");
				let alfa = format!("&H{:02X}&", 255 - a);
				let onceki_alfa = islemler::etiket_degeri(&satir.metin, secim.start, &format!("{sira}a"));
				satir.metin = islemler::etiket_uygula(&satir.metin, secim.clone(), &format!("{sira}c"), &renk, "");
				if a != 255 || onceki_alfa.is_some() {
					satir.metin = islemler::etiket_uygula(&satir.metin, secim.clone(), &format!("{sira}a"), &alfa, "");
				}
			});
		} else if acik {
			self.ek.renk = Some(sec);
		}
	}

	fn font_penceresi(&mut self, ctx: &egui::Context) {
		let Some(mut sec) = self.ek.font.take() else { return };
		if self.secili != Some(sec.satir) { return; }
		let (mut acik, mut uygula) = (true, false);
		let mut aileler: Vec<String> = self.stiller.iter().map(|stil| stil.font.clone()).collect();
		aileler.sort();
		aileler.dedup();
		pencere(ctx, "Yazı tipi", &mut acik).resizable(false).show(ctx, |ui| {
			ui.horizontal(|ui| {
				ui.add(TextEdit::singleline(&mut sec.deger.ad).hint_text("Aile adı").desired_width(200.0));
				ui.menu_button("Stillerden", |ui| for aile in aileler {
					if ui.button(&aile).clicked() { sec.deger.ad = aile; ui.close(); }
				});
			});
			ui.horizontal(|ui| { ui.label("Boyut"); ui.add(egui::DragValue::new(&mut sec.deger.boy).range(1.0..=2000.0)); });
			ui.checkbox(&mut sec.deger.kalin, "Kalın");
			ui.checkbox(&mut sec.deger.italik, "İtalik");
			ui.checkbox(&mut sec.deger.alti_cizili, "Altı çizili");
			uygula = ui.add_enabled(sec.deger != sec.ilk && !sec.deger.ad.trim().is_empty(), egui::Button::new("Uygula")).clicked();
		});
		if uygula {
			let (ilk, yeni, secim) = (&sec.ilk, &sec.deger, sec.secim.clone());
			let bit = |acik: bool| u8::from(acik).to_string();
			let etiketler = [
				("fn", ilk.ad.clone(), yeni.ad.trim().to_owned()), ("fs", ilk.boy.to_string(), yeni.boy.to_string()),
				("b", bit(ilk.kalin), bit(yeni.kalin)), ("i", bit(ilk.italik), bit(yeni.italik)),
				("u", bit(ilk.alti_cizili), bit(yeni.alti_cizili)),
			];
			self.satirlari_duzenle(vec![sec.satir], "Yazı tipi değişti", |_, satir| {
				// Sondaki etiketler önce yazılır; baştakiler konumları kaydırmaz.
				for (ad, eski, yeni) in etiketler.iter().filter(|(_, eski, yeni)| eski != yeni) {
					if secim.end > secim.start { satir.metin = islemler::etiket_koy(&satir.metin, secim.end, ad, eski); }
					let _ = yeni;
				}
				for (ad, _, yeni) in etiketler.iter().filter(|(_, eski, yeni)| eski != yeni) {
					satir.metin = islemler::etiket_koy(&satir.metin, secim.start, ad, yeni);
				}
			});
		} else if acik {
			self.ek.font = Some(sec);
		}
	}

	fn hizala_penceresi(&mut self, ctx: &egui::Context) {
		let Some(mut ayar) = self.ek.hizala.take() else { return };
		let Some(video) = &self.video else { return };
		let (mut acik, mut basla) = (true, false);
		pencere(ctx, "Videoya hizala", &mut acik).resizable(false).show(ctx, |ui| {
			ui.label("Seçilen noktanın rengi değişmediği sürece uzanan kare aralığını bulur ve seçili satırlara yazar.");
			ui.horizontal(|ui| {
				ui.label("Nokta (video pikseli)");
				ui.add(egui::DragValue::new(&mut ayar.x).range(0..=video.w as i32 - 1));
				ui.add(egui::DragValue::new(&mut ayar.y).range(0..=video.hgt as i32 - 1));
			});
			ui.add(egui::Slider::new(&mut ayar.tolerans, 0..=100).text("Tolerans"));
			match &ayar.arama {
				Some(arama) => { ui.horizontal(|ui| { ui.spinner(); ui.label(format!("{} – {}. kare", arama.bas, arama.son)); }); }
				None => basla = ui.add_enabled(!self.selected_rows().is_empty(), egui::Button::new("Ara ve uygula")).clicked(),
			}
		});
		if basla {
			match video.piksel(video.frame, ayar.x, ayar.y) {
				Ok(renk) => ayar.arama = Some(HizaArama { renk, bas: video.frame, son: video.frame, bas_bitti: false, son_bitti: false }),
				Err(hata) => self.note = hata,
			}
		}
		if acik { self.ek.hizala = Some(ayar); }
	}

	/// Aramayı kare kare ilerletir; arayüz donmasın diye tur başına süre sınırlıdır.
	fn hizalama_adimi(&mut self, ctx: &egui::Context) {
		let (Some(video), Some(ayar)) = (&self.video, self.ek.hizala.as_mut()) else { return };
		let (x, y, tolerans) = (ayar.x, ayar.y, ayar.tolerans);
		let Some(arama) = ayar.arama.as_mut() else { return };
		let basla = Instant::now();
		let renk = arama.renk;
		let ayni = |kare: i32| video.piksel(kare, x, y).is_ok_and(|piksel| {
			piksel.iter().zip(renk).all(|(&a, b)| i32::from(a).abs_diff(i32::from(b)) <= tolerans as u32)
		});
		while basla.elapsed() < Duration::from_millis(30) {
			if !arama.son_bitti {
				if arama.son + 1 < video.kareler && ayni(arama.son + 1) { arama.son += 1; } else { arama.son_bitti = true; }
			} else if !arama.bas_bitti {
				if arama.bas > 0 && ayni(arama.bas - 1) { arama.bas -= 1; } else { arama.bas_bitti = true; }
			} else {
				let (bas, son) = (video.bas_zamani(arama.bas), video.bitis_zamani(arama.son));
				self.ek.hizala = None;
				self.secilileri_duzenle("Videoya hizalandı", |_, satir| { satir.bas = bas; satir.son = son; });
				return;
			}
		}
		ctx.request_repaint();
	}

	fn betik_ozellikleri(&mut self, ctx: &egui::Context) {
		let Some(mut alanlar) = self.ek.ozellik.take() else { return };
		let (mut acik, mut uygula, mut videodan) = (true, false, false);
		pencere(ctx, "Betik özellikleri", &mut acik).default_width(420.0).show(ctx, |ui| {
			egui::Grid::new("betik-ozellikleri").num_columns(2).show(ui, |ui| for (ad, etiket, deger) in &mut alanlar {
				ui.label(*etiket);
				let secenekler: &[&str] = match *ad {
					"YCbCr Matrix" => &["", "None", "TV.601", "PC.601", "TV.709", "PC.709", "TV.FCC", "PC.FCC", "TV.240M", "PC.240M"],
					"WrapStyle" => &["0", "1", "2", "3"],
					"ScaledBorderAndShadow" => &["yes", "no"],
					"Collisions" => &["Normal", "Reverse"],
					_ => &[],
				};
				if secenekler.is_empty() {
					ui.add(TextEdit::singleline(deger).desired_width(240.0));
				} else {
					let goster = |secenek: &str| match (*ad, secenek) {
						("WrapStyle", "0") => "0: Dengeli, üst satır uzun".into(), ("WrapStyle", "1") => "1: Satır sonunda".into(),
						("WrapStyle", "2") => "2: Kaydırma yok".into(), ("WrapStyle", "3") => "3: Dengeli, alt satır uzun".into(),
						(_, "yes") => "Evet".into(), (_, "no") => "Hayır".into(),
						("Collisions", "Normal") => "Yeni satır üste".into(), ("Collisions", "Reverse") => "Yeni satır alta".into(),
						(_, "") => "Belirtilmemiş".into(),
						(_, diger) => diger.to_owned(),
					};
					egui::ComboBox::from_id_salt(*ad).selected_text(goster(deger)).show_ui(ui, |ui| for secenek in secenekler {
						ui.selectable_value(deger, (*secenek).to_owned(), goster(secenek));
					});
				}
				ui.end_row();
			});
			videodan = ui.add_enabled(self.video.is_some(), egui::Button::new("Çözünürlüğü videodan al")).clicked();
			ui.separator();
			uygula = ui.button("Uygula").clicked();
		});
		if let Some(video) = self.video.as_ref().filter(|_| videodan) {
			for (ad, _, deger) in &mut alanlar {
				match *ad { "PlayResX" => *deger = video.w.to_string(), "PlayResY" => *deger = video.hgt.to_string(), _ => {} }
			}
		}
		if uygula {
			let gecerli = alanlar.iter().filter(|(ad, ..)| ad.starts_with("PlayRes"))
				.all(|(.., deger)| deger.is_empty() || deger.trim().parse::<u32>().is_ok_and(|sayi| sayi > 0));
			if !gecerli {
				self.note = "Genişlik ve yükseklik pozitif sayı olmalı".into();
			} else if self.apply_document_edit("Betik özellikleri kaydedildi", |h| {
				alanlar.iter().filter(|(ad, _, deger)| bilgi_al(h, ad) != *deger).try_for_each(|(ad, _, deger)| bilgi_yaz(h, ad, deger.trim()))
			}) { return; }
		}
		if acik { self.ek.ozellik = Some(alanlar); }
	}

	fn stil_asistani(&mut self, ctx: &egui::Context) {
		let Some(mut yazilan) = self.ek.stil_asistani.take() else { return };
		let Some(i) = self.secili else { return };
		let mut acik = true;
		let mut secilen = None;
		let mut onizle = false;
		let mut gec = 0;
		pencere(ctx, "Stil asistanı", &mut acik).default_width(360.0).show(ctx, |ui| {
			ui.label(format!("Satır {} / {} · {}", i + 1, self.rows.len(), self.rows[i].stil));
			ui.label(RichText::new(islemler::etiketsiz(&self.rows[i].text).replace("\\N", "\n")).strong());
			let yanit = ui.add(TextEdit::singleline(&mut yazilan).hint_text("Stil adının başını yaz, Enter ile uygula"));
			ilk_odak(ui, &yanit);
			let terim = yazilan.to_lowercase();
			let uyan: Vec<&str> = self.stiller.iter().map(|stil| stil.name.as_str()).filter(|ad| ad.to_lowercase().starts_with(&terim)).collect();
			if yanit.lost_focus() && ui.input(|girdi| girdi.key_pressed(egui::Key::Enter)) {
				if yazilan.is_empty() { gec = 1; } else { secilen = uyan.first().map(|ad| (*ad).to_owned()); }
				yanit.request_focus();
			}
			ScrollArea::vertical().max_height(220.0).show(ui, |ui| for ad in uyan {
				if ui.selectable_label(self.rows[i].stil == ad, ad).clicked() { secilen = Some(ad.to_owned()); }
			});
			ui.horizontal_wrapped(|ui| {
				// Aegisub: PageUp/PageDown satır değiştirir, F8 seçilen stili uygulayıp satırda kalır.
				let tus = |tus| ui.input_mut(|girdi| girdi.consume_key(egui::Modifiers::NONE, tus));
				let (onceki, sonraki) = (tus(egui::Key::PageUp), tus(egui::Key::PageDown));
				onizle = tus(egui::Key::F8);
				if ui.button("Önceki").on_hover_text("PageUp").clicked() || onceki { gec = -1; }
				if ui.button("Sonraki").on_hover_text("PageDown").clicked() || sonraki { gec = 1; }
				onizle |= ui.button("Uygula, satırda kal").on_hover_text("F8").clicked();
				if ui.add_enabled(self.video.is_some(), egui::Button::new("Videoda oynat")).clicked() { self.oynat_komutu = Some(OynatKomutu::Satir); }
			});
		});
		if onizle && !yazilan.is_empty() {
			let terim = yazilan.to_lowercase();
			let stil = self.stiller.iter().map(|stil| &stil.name).find(|ad| ad.to_lowercase().starts_with(&terim)).cloned();
			if let Some(stil) = stil.filter(|stil| self.rows[i].stil != *stil) {
				self.satirlari_duzenle(vec![i], "Stil uygulandı", |_, satir| satir.stil.clone_from(&stil));
			}
		}
		if let Some(stil) = secilen {
			if self.rows[i].stil != stil { self.satirlari_duzenle(vec![i], "Stil uygulandı", |_, satir| satir.stil.clone_from(&stil)); }
			yazilan.clear();
			gec = 1;
		}
		if gec != 0 { self.satira_git(gec, false); }
		if acik { self.ek.stil_asistani = Some(yazilan); }
	}

	fn ekler_penceresi(&mut self, ctx: &egui::Context) {
		let (true, Some(h)) = (self.ek.ekler_acik, self.handle) else { return };
		let ekler = ekleri_al(h);
		let mut acik = true;
		let (mut cikar, mut sil) = (None, None);
		pencere(ctx, "Ekler", &mut acik).default_width(400.0).show(ctx, |ui| {
			if ekler.is_empty() { ui.label("Bu altyazıda gömülü dosya yok."); }
			ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
				egui::Grid::new("ekler").num_columns(4).striped(true).show(ui, |ui| for (i, (ad, boy, font)) in ekler.iter().enumerate() {
					ui.label(ad);
					ui.label(format!("{} · {:.1} KB", if *font { "Yazı tipi" } else { "Grafik" }, *boy as f64 / 1024.0));
					if ui.button("Çıkar…").clicked() { cikar = Some(i); }
					if ui.button("Sil").clicked() { sil = Some(i); }
					ui.end_row();
				});
			});
			ui.horizontal(|ui| {
				if ui.button("Yazı tipi ekle…").clicked() { self.tarayici_ac(SecimTur::Font); }
				if ui.button("Grafik ekle…").clicked() { self.tarayici_ac(SecimTur::Ek); }
			});
		});
		self.ek.ekler_acik = acik;
		if let Some(i) = cikar {
			let ad = Path::new(&ekler[i].0);
			let govde = ad.file_stem().unwrap_or_default().to_string_lossy().into_owned();
			let uzanti = ad.extension().map_or("bin".into(), |uzanti| uzanti.to_string_lossy().into_owned());
			if let Some(yol) = self.kayit_yolu("Eki çıkar", &govde, &uzanti, "Ek", None) {
				self.note = match ek_cikar(h, i, Path::new(&yol)) { Ok(()) => format!("Çıkarıldı: {yol}"), Err(hata) => hata };
			}
		}
		if let Some(i) = sil { self.apply_document_edit("Ek silindi", |h| abi(unsafe { velnosub_abi_attachment_delete(h, i as c_int) })); }
	}

	fn sorular(&mut self, ctx: &egui::Context) {
		self.kapsayici_penceresi(ctx);
		if let Some(bagli) = self.ek.bagli_soru.take() {
			let mut yanit = None;
			let pencere = egui::Modal::new(egui::Id::unique("bagli-dosyalar")).show(ctx, |ui| {
				ui.heading("Bağlı dosyalar açılsın mı?");
				for yol in [&bagli.video, &bagli.ses, &bagli.zaman, &bagli.ana_kare].into_iter().filter(|yol| !yol.is_empty() && *yol != "?video") { ui.label(yol); }
				ui.horizontal(|ui| {
					if ui.button("Aç").clicked() { yanit = Some(true); }
					if ui.button("Açma").clicked() { yanit = Some(false); }
				});
			});
			if pencere.should_close() { yanit = Some(false); }
			match yanit {
				Some(true) => self.baglilari_ac(bagli),
				Some(false) => {}
				None => self.ek.bagli_soru = Some(bagli),
			}
		}
		if self.ek.cozunurluk_soru {
			let boyutlar = self.script_size().zip(self.video.as_ref().map(|video| (video.w as i32, video.hgt as i32)));
			let Some(((bx, by), (vx, vy))) = boyutlar else { self.ek.cozunurluk_soru = false; return };
			let pencere = egui::Modal::new(egui::Id::unique("cozunurluk")).show(ctx, |ui| {
				ui.heading("Altyazı ve video oranı farklı");
				ui.label(format!("Altyazı {bx}×{by}, video {vx}×{vy}."));
				ui.horizontal(|ui| {
					if ui.button("Altyazıyı uyarla…").clicked() { self.ek.cozunurluk_soru = false; self.open_resample_dialog(); }
					if ui.button("Olduğu gibi bırak").clicked() { self.ek.cozunurluk_soru = false; }
				});
			});
			if pencere.should_close() { self.ek.cozunurluk_soru = false; }
		}
	}

	fn bilgi_pencereleri(&mut self, ctx: &egui::Context) {
		if let Some(dosyalar) = self.ek.kurtarma.take() {
			let mut acik = true;
			let mut secilen = None;
			pencere(ctx, "Kurtarma kopyaları", &mut acik).default_width(420.0).show(ctx, |ui| {
				if dosyalar.is_empty() { ui.label("Henüz kurtarma kopyası yok."); }
				ScrollArea::vertical().max_height(320.0).show(ui, |ui| for (yol, ad) in &dosyalar {
					if ui.button(ad).clicked() { secilen = Some(yol.clone()); }
				});
			});
			if let Some(yol) = secilen {
				if let Err(hata) = self.belge_ac(&yol.to_string_lossy()) { self.note = format!("Açılamadı: {hata}"); }
			} else if acik {
				self.ek.kurtarma = Some(dosyalar);
			}
		}
		pencere(ctx, "İşlem günlüğü", &mut self.ek.gunluk_acik).default_width(480.0).show(ctx, |ui| {
			if ui.button("Tümünü kopyala").clicked() { ctx.copy_text(self.ek.gunluk.join("\n")); }
			ScrollArea::vertical().max_height(320.0).stick_to_bottom(true).show(ui, |ui| for satir in &self.ek.gunluk { ui.label(satir); });
		});
		if let Some(sonuc) = self.ek.guncelleme_bekleyen.as_ref().and_then(|al| al.try_recv().ok()) {
			self.ek.guncelleme = Some(sonuc.unwrap_or_else(|hata| hata));
			self.ek.guncelleme_bekleyen = None;
		}
		if let Some(sonuc) = self.ek.guncelleme.clone() {
			let mut acik = true;
			pencere(ctx, "Güncelleme", &mut acik).resizable(false).show(ctx, |ui| {
				ui.label(sonuc);
				ui.hyperlink_to("Sürümler sayfasını aç", crate::guncelleme::SAYFA);
			});
			if !acik { self.ek.guncelleme = None; }
		}
		pencere(ctx, "Hakkında", &mut self.ek.hakkinda_acik).resizable(false).show(ctx, |ui| {
			let kimlik = egui::Id::unique("velnosub-logo");
			let logo = ui.data(|veri| veri.get_temp::<egui::TextureHandle>(kimlik)).unwrap_or_else(|| {
				let simge = crate::simge();
				let resim = egui::ColorImage::from_rgba_unmultiplied([simge.width as usize, simge.height as usize], &simge.rgba);
				let doku = ui.ctx().load_texture("velnosub-logo", resim, egui::TextureOptions::LINEAR);
				ui.data_mut(|veri| veri.insert_temp(kimlik, doku.clone()));
				doku
			});
			ui.add(egui::Image::new((logo.id(), egui::vec2(96.0, 96.0))).alt_text("Velnosub logosu"));
			ui.heading("Velnosub");
			ui.label("Aegisub çekirdeği üzerine kurulu altyazı düzenleyici.");
			ui.label(format!("Arayüz sürümü {}", env!("CARGO_PKG_VERSION")));
			ui.hyperlink("https://github.com/velnoxy/velnosub");
		});
		if let Some(video) = &self.video {
			pencere(ctx, "Video ayrıntıları", &mut self.ek.ayrinti_acik).resizable(false).show(ctx, |ui| {
				let sure = i64::from(video.kare_zamani(video.kareler - 1));
				egui::Grid::new("video-ayrinti").num_columns(2).show(ui, |ui| {
					for (ad, deger) in [
						("Dosya", video.yol.clone()), ("Çözünürlük", format!("{}×{} ({:.3}:1)", video.w, video.hgt, video.w as f32 / video.hgt as f32)),
						("Kare hızı", format!("{:.3}", video.fps)), ("Uzunluk", format!("{} kare, {}", video.kareler, ms_ass(sure))),
						("Ana kare", video.keyframes().len().to_string()), ("Çözücü", video.info.clone()),
					] { ui.label(ad); ui.label(deger); ui.end_row(); }
				});
			});
		}
	}

	fn ayrik_video_penceresi(&mut self, ctx: &egui::Context) {
		if !self.ek.ayrik_video || self.video.is_none() { return; }
		let kurucu = egui::ViewportBuilder::default().with_icon(crate::simge()).with_title("Velnosub — Video").with_inner_size([960.0, 620.0]);
		ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("ayrik-video"), kurucu, |ui, _| {
			CentralPanel::default().show(ui, |ui| self.video_paneli(ui));
			if ui.input(|girdi| girdi.viewport().close_requested()) { self.ek.ayrik_video = false; }
		});
	}

	// ---- yazı tipi toplayıcı ----

	pub(super) fn font_collector_window(&mut self, ctx: &egui::Context) {
		let Some((surum, kayitlar)) = self.font_collector.take() else { return };
		if surum != self.current_revision { self.open_font_collector(); return; }
		#[derive(Clone, Copy, PartialEq)]
		enum Is { Yok, Tara, Gom, BetikKlasoru, Klasor, Zip, Video }
		let (mut acik, mut is) = (true, Is::Yok);
		// Tercihler > Yollar; varsayılanı altyazının klasörüdür.
		let toplama = self.yol_coz(&ayarlar::metin("Path/Fonts Collector Destination")).filter(|_| !cfg!(target_os = "android"));
		let eksik = kayitlar.iter().filter(|kayit| kayit.status == 0).count();
		pencere(ctx, "Yazı tipi toplayıcı", &mut acik)
			.default_width((ctx.content_rect().width() - 36.0).clamp(220.0, 520.0)).show(ctx, |ui| {
			if kayitlar.is_empty() {
				ui.label("Metin içeren altyazı satırı yok.");
			} else if eksik == 0 {
				ui.label(format!("{} yazı tipinin tümü bulundu.", kayitlar.len()));
			} else {
				ui.label(format!("{} yazı tipinden {eksik} tanesi bulunamadı.", kayitlar.len()));
			}
			ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.45).show(ui, |ui| for kayit in &kayitlar {
				let kalin = if kayit.bold { " · kalın" } else { "" };
				let italik = if kayit.italic { " · italik" } else { "" };
				ui.label(RichText::new(format!("{}{kalin}{italik}", kayit.family)).strong());
				ui.label(match kayit.status {
					1 => format!("Bulundu: {}", kayit.path),
					2 => format!("Altyazıya gömülü: {}", kayit.path),
					3 => format!("Aile bulundu ama bu kalınlık/eğim yok, oynatıcı yapay üretir: {}", kayit.path),
					_ => "Bulunamadı".into(),
				});
				if !kayit.missing.is_empty() { ui.label(format!("Yazı tipinde olmayan karakterler: {}", kayit.missing)); }
				ui.separator();
			});
			let var = kayitlar.iter().any(|kayit| kayit.status != 0);
			if let Some(klasor) = &toplama { ui.label(RichText::new(format!("Toplama klasörü: {}", klasor.display())).weak()); }
			ui.horizontal_wrapped(|ui| {
				let mut dugme = |ui: &mut egui::Ui, etkin: bool, ad: &str, hedef: Is| {
					if ui.add_enabled(etkin, egui::Button::new(ad)).clicked() { is = hedef; }
				};
				dugme(ui, var && self.belge_bicimi() == "ass", "Altyazıya göm", Is::Gom);
				dugme(ui, var && toplama.is_some(), "Toplama klasörüne kopyala", Is::BetikKlasoru);
				dugme(ui, var, "Klasöre kopyala…", Is::Klasor);
				dugme(ui, var, "ZIP olarak kaydet…", Is::Zip);
				dugme(ui, self.video.is_some(), "Videodaki yazı tiplerini göm", Is::Video);
				dugme(ui, true, "Yeniden tara", Is::Tara);
			});
			ui.label(RichText::new(&self.note).weak());
		});
		match is {
			Is::Yok => {}
			Is::Tara => { self.open_font_collector(); return; }
			Is::Gom => { self.fontlari_gom(&kayitlar); return; }
			Is::Video => { self.video_fontlari_gom(); return; }
			Is::BetikKlasoru | Is::Klasor => {
				let klasor = if is == Is::BetikKlasoru { toplama } else { self.klasor_sec("Yazı tiplerinin kopyalanacağı klasör") };
				if let Some(klasor) = klasor {
					self.note = match self.font_dosyalari(&kayitlar).and_then(|dosyalar| {
						std::fs::create_dir_all(&klasor).map_err(|hata| hata.to_string())?;
						for (ad, veri) in &dosyalar {
							let hedef = klasor.join(ad);
							// Aynı adlı farklı dosyanın üzerine yazma.
							match std::fs::read(&hedef) {
								Ok(eski) if eski == *veri => continue,
								Ok(_) => return Err(format!("{} zaten var ve farklı", hedef.display())),
								Err(_) => std::fs::write(&hedef, veri).map_err(|hata| hata.to_string())?,
							}
						}
						Ok(dosyalar.len())
					}) {
						Ok(adet) => format!("{adet} yazı tipi kopyalandı: {}", klasor.display()),
						Err(hata) => format!("Yazı tipleri kopyalanamadı: {hata}"),
					};
				}
			}
			Is::Zip => {
				let ad = self.path.as_deref().and_then(|yol| Path::new(yol).file_stem()).and_then(|ad| ad.to_str()).unwrap_or("altyazi").to_owned();
				if let Some(yol) = self.kayit_yolu("Yazı tiplerini ZIP olarak kaydet", &format!("{ad}-fontlar"), "zip", "ZIP arşivi", None) {
					self.note = match self.font_dosyalari(&kayitlar).and_then(|dosyalar| islemler::zip_yaz(&dosyalar))
						.and_then(|zip| std::fs::write(&yol, zip).map_err(|hata| hata.to_string())) {
						Ok(()) => format!("Kaydedildi: {yol}"),
						Err(hata) => format!("ZIP yazılamadı: {hata}"),
					};
				}
			}
		}
		if acik { self.font_collector = Some((surum, kayitlar)); }
	}

	/// Bulunan yazı tiplerinin (ad, içerik) listesi; gömülü olanlar çözülür.
	fn font_dosyalari(&self, kayitlar: &[FontUsage]) -> Result<Vec<(String, Vec<u8>)>, String> {
		let h = self.handle.ok_or("Açık altyazı yok")?;
		let ekler = ekleri_al(h);
		let mut dosyalar = BTreeMap::new();
		for kayit in kayitlar.iter().filter(|kayit| kayit.status != 0) {
			let ad = Path::new(&kayit.path).file_name().map(|ad| ad.to_string_lossy().into_owned()).ok_or("Yazı tipi yolu geçersiz")?;
			if dosyalar.contains_key(&ad) { continue; }
			let veri = match ekler.iter().position(|ek| ek.0 == kayit.path) {
				Some(i) => {
					let gecici = Path::new(&alt_onbellek_ana()).join(format!("velnosub-font-{}-{i}", std::process::id()));
					ek_cikar(h, i, &gecici)?;
					let veri = std::fs::read(&gecici);
					let _ = std::fs::remove_file(&gecici);
					veri
				}
				None => std::fs::read(&kayit.path),
			}.map_err(|hata| format!("{ad}: {hata}"))?;
			dosyalar.insert(ad, veri);
		}
		Ok(dosyalar.into_iter().collect())
	}

	fn fontlari_gom(&mut self, kayitlar: &[FontUsage]) {
		let yollar: std::collections::BTreeSet<&str> = kayitlar.iter().filter(|kayit| kayit.status != 0)
			.map(|kayit| kayit.path.as_str()).filter(|yol| Path::new(yol).is_file()).collect();
		if yollar.is_empty() {
			self.note = "Bulunan yazı tipleri zaten gömülü".into();
		} else {
			let etiket = format!("{} yazı tipi altyazıya gömüldü", yollar.len());
			self.apply_document_edit(&etiket, |h| yollar.iter().try_for_each(|yol| {
				let yol = c_metin(yol)?;
				abi(unsafe { velnosub_abi_attach_font(h, yol.as_ptr()) })
			}));
		}
		self.fontlari_yeniden_tara();
	}

	/// Mkv gibi kapsayıcılara gömülü yazı tiplerini çıkarıp altyazıya ekler.
	fn video_fontlari_gom(&mut self) {
		let (Some(video), Some(h)) = (&self.video, self.handle) else { return };
		let klasor = Path::new(&alt_onbellek_ana()).join(format!("video-fontlari-{}", std::process::id()));
		let gomulu: std::collections::BTreeSet<String> = ekleri_al(h).into_iter().map(|ek| ek.0).collect();
		unsafe extern "C" fn al(veri: *mut std::ffi::c_void, yol: *const c_char) {
			(*veri.cast::<Vec<String>>()).push(CStr::from_ptr(yol).to_string_lossy().into_owned());
		}
		let mut yollar: Vec<String> = Vec::new();
		let sonuc = std::fs::create_dir_all(&klasor).map_err(|hata| hata.to_string()).and_then(|()| {
			let (yol, c_klasor) = (c_metin(&video.yol)?, c_metin(&klasor.to_string_lossy())?);
			abi(unsafe { velnosub_abi_media_fonts(yol.as_ptr(), c_klasor.as_ptr(), (&mut yollar as *mut Vec<String>).cast(), al) })
		});
		yollar.sort();
		yollar.dedup();
		yollar.retain(|yol| Path::new(yol).file_name().is_some_and(|ad| !gomulu.contains(ad.to_string_lossy().as_ref())));
		match sonuc {
			Err(hata) => self.note = format!("Videodaki yazı tipleri alınamadı: {hata}"),
			Ok(()) if yollar.is_empty() => self.note = "Videoda eklenecek yazı tipi yok".into(),
			Ok(()) => {
				let etiket = format!("Videodan {} yazı tipi altyazıya eklendi", yollar.len());
				self.apply_document_edit(&etiket, |h| yollar.iter().try_for_each(|yol| {
					let yol = c_metin(yol)?;
					abi(unsafe { velnosub_abi_attach_font(h, yol.as_ptr()) })
				}));
			}
		}
		let _ = std::fs::remove_dir_all(&klasor);
		self.fontlari_yeniden_tara();
	}

	fn fontlari_yeniden_tara(&mut self) {
		let not = self.note.clone();
		self.open_font_collector();
		if self.font_collector.is_some() { self.note = not; }
	}

	// ---- kısayollar ----

	pub(super) fn komut_listesi(&mut self, ui: &mut egui::Ui, sorgu: &str, (yukari, asagi, enter): (usize, usize, bool)) -> Option<&'static super::komutlar::Komut> {
		let terim = islemler::ara_sade(sorgu);
		let uyan: Vec<_> = KOMUTLAR.iter().filter_map(|komut| {
			let yer = komut.menu.replace('|', " › ");
			let ad = if yer.is_empty() { komut.etiket.to_owned() } else { format!("{yer} › {}", komut.etiket) };
			let sade = islemler::ara_sade(&ad);
			terim.split_whitespace().all(|kelime| sade.contains(kelime)).then_some((komut, ad))
		}).collect();
		// Oklar vurguyu taşır, Enter vurgulu komutu çalıştırır; sorgu değişince başa dönülür.
		let id = egui::Id::unique("komut-paleti-sira");
		let (eski, mut sira) = ui.data(|veri| veri.get_temp::<(String, usize)>(id)).unwrap_or_default();
		if eski != terim { sira = 0; }
		sira = (sira + asagi).saturating_sub(yukari).min(uyan.len().saturating_sub(1));
		let tasindi = yukari + asagi > 0;
		let mut secilen = None;
		if uyan.is_empty() { ui.label("Eşleşen komut yok"); }
		ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| for (i, (komut, ad)) in uyan.into_iter().enumerate() {
			let uygun = self.kosul_uygun(komut.kosul);
			let dugme = egui::Button::selectable(i == sira, ad).shortcut_text(self.kisayol_metni(ui.ctx(), komut)).min_size(egui::vec2(ui.available_width(), 0.0));
			let yanit = ui.add_enabled(uygun, dugme);
			if i == sira && tasindi { yanit.scroll_to_me(None); }
			if yanit.clicked() || (enter && uygun && i == sira) { secilen = Some(komut); }
		});
		ui.data_mut(|veri| veri.insert_temp(id, (terim, if secilen.is_some() { 0 } else { sira })));
		secilen
	}

	// ---- düzenleme kutusu ----

	/// Karakter sayacı: (en uzun satırın karakteri, CPS).
	pub(super) fn karakter_ozeti(metin: &str, sure: i64) -> (usize, f32) {
		let (bosluk, noktalama) = (ayarlar::acik("Subtitle/Character Counter/Ignore Whitespace"), ayarlar::acik("Subtitle/Character Counter/Ignore Punctuation"));
		let en_uzun = metin.split("\\N").map(|satir| islemler::karakter_say(satir, bosluk, noktalama)).max().unwrap_or(0);
		let toplam = islemler::karakter_say(metin, bosluk, noktalama);
		(en_uzun, if sure > 0 { toplam as f32 * 1000.0 / sure as f32 } else { 0.0 })
	}

	pub(super) fn cps_rengi(ui: &egui::Ui, cps: f32) -> Option<Color32> {
		if cps > ayarlar::sayi("Subtitle/Character Counter/CPS Error Threshold") as f32 {
			Some(ayarlar::renk("Colour/Subtitle Grid/CPS Error").unwrap_or(ui.visuals().error_fg_color))
		} else {
			(cps > ayarlar::sayi("Subtitle/Character Counter/CPS Warning Threshold") as f32).then_some(ui.visuals().warn_fg_color)
		}
	}
}

fn kaynak_klasoru(yol: &str) -> PathBuf { Path::new(yol).parent().map(Path::to_path_buf).unwrap_or_default() }

fn ek_cikar(h: c_int, i: usize, yol: &Path) -> Result<(), String> {
	let yol = c_metin(&yol.to_string_lossy())?;
	abi(unsafe { velnosub_abi_attachment_extract(h, i as c_int, yol.as_ptr()) })
}

fn secim_kutusu(ui: &mut egui::Ui, kimlik: &str, secili: &mut usize, adlar: &[&str]) {
	egui::ComboBox::from_id_salt(kimlik).selected_text(adlar[*secili]).show_ui(ui, |ui| {
		for (i, ad) in adlar.iter().enumerate() { ui.selectable_value(secili, i, *ad); }
	});
}

impl VideoSection {
	/// Tek pikselin RGB değeri (video koordinatı).
	fn piksel(&self, kare: i32, x: i32, y: i32) -> Result<[u8; 3], String> {
		if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.hgt { return Err("Nokta videonun dışında".into()); }
		let [r, g, b, _] = self.resim_al(kare)?.pixels[y as usize * self.w + x as usize].to_array();
		Ok([r, g, b])
	}
}

/// Düzenleme kutusunun renklendirilmiş yerleşimi (`Subtitle/Highlight/Syntax`).
/// `sozluk` verilirse bilmediği sözcüklerin altı çizilir.
pub(super) fn renkli_metin(
	ui: &egui::Ui, metin: &str, genislik: f32, sozluk: Option<&spellbook::Dictionary>,
) -> std::sync::Arc<egui::Galley> {
	use islemler::Parca;
	let font = egui::TextStyle::Body.resolve(ui.style());
	let gorsel = ui.visuals();
	let normal = ayarlar::renk("Colour/Subtitle/Syntax/Normal").unwrap_or(gorsel.text_color());
	let mut is = egui::text::LayoutJob::default();
	is.wrap.max_width = genislik;
	let yanlislar: Vec<std::ops::Range<usize>> = sozluk.map_or_else(Vec::new, |sozluk|
		crate::spelling::words(metin).filter(|aralik| !sozluk.check(&metin[aralik.clone()])).collect());
	let cizgi = egui::Stroke::new(1.5, gorsel.error_fg_color);
	// Parça, yanlış sözcüklerin sınırlarından bölünerek eklenir.
	let mut ekle = |aralik: std::ops::Range<usize>, renk: Color32| {
		let mut at = aralik.start;
		while at < aralik.end {
			let yanlis = yanlislar.iter().find(|yanlis| yanlis.end > at);
			let altta = yanlis.is_some_and(|yanlis| yanlis.start <= at);
			let son = yanlis.map_or(aralik.end, |yanlis| if altta { yanlis.end } else { yanlis.start }).min(aralik.end);
			let mut bicim = egui::TextFormat::simple(font.clone(), renk);
			if altta { bicim.underline = cizgi; }
			is.append(&metin[at..son], 0.0, bicim);
			at = son;
		}
	};
	if ayarlar::acik("Subtitle/Highlight/Syntax") {
		let koyu = gorsel.dark_mode;
		let sec = |ad: &str, acik_tema: Color32, koyu_tema: Color32| ayarlar::renk(ad).unwrap_or(if koyu { koyu_tema } else { acik_tema });
		for (aralik, tur) in islemler::renk_parcalari(metin) {
			let renk = match tur {
				Parca::Normal => normal,
				Parca::Ayrac => sec("Colour/Subtitle/Syntax/Brackets", Color32::from_rgb(20, 50, 255), Color32::from_rgb(130, 160, 255)),
				Parca::Ters => sec("Colour/Subtitle/Syntax/Slashes", Color32::from_rgb(200, 0, 160), Color32::from_rgb(255, 130, 220)),
				Parca::Etiket => sec("Colour/Subtitle/Syntax/Tags", Color32::from_rgb(90, 90, 90), Color32::from_rgb(190, 190, 200)),
				Parca::Deger => sec("Colour/Subtitle/Syntax/Parameters", Color32::from_rgb(40, 90, 40), Color32::from_rgb(140, 210, 140)),
				Parca::SatirSonu => sec("Colour/Subtitle/Syntax/Line Break", Color32::from_gray(110), Color32::from_gray(160)),
				Parca::Aciklama => sec("Colour/Subtitle/Syntax/Comment", Color32::from_gray(90), Color32::from_gray(170)),
				Parca::Hata => sec("Colour/Subtitle/Syntax/Error", gorsel.error_fg_color, gorsel.error_fg_color),
			};
			ekle(aralik, renk);
		}
	} else {
		ekle(0..metin.len(), normal);
	}
	if is.text.is_empty() { is.append(metin, 0.0, egui::TextFormat::simple(font, normal)); }
	ui.fonts_mut(|fontlar| fontlar.layout_job(is))
}

/// Ekrandaki en üst araç penceresi. egui'nin `top_layer_id`si kapanmış pencereleri de sayar.
fn ust_pencere(ctx: &egui::Context) -> Option<egui::LayerId> {
	ctx.memory(|bellek| {
		let gorunen = bellek.areas().visible_layer_ids();
		bellek.layer_ids().filter(|katman| katman.order == egui::Order::Middle && gorunen.contains(katman)).last()
	})
}

fn escape_kapatir(ctx: &egui::Context, id: egui::Id) -> bool {
	ust_pencere(ctx) == Some(egui::LayerId::new(egui::Order::Middle, id))
		&& !egui::Popup::is_any_open(ctx) && ctx.input(|girdi| girdi.key_pressed(egui::Key::Escape))
}

/// Android'in Geri tuşu önce açık menüyü, sonra en üst pencereyi kapatır.
/// `false`: kapatılacak bir şey yok, uygulamadan çıkılabilir.
#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
pub(super) fn geri_tusu(ctx: &egui::Context) -> bool {
	if egui::Popup::is_any_open(ctx) {
		egui::Popup::close_all(ctx);
	} else if ctx.memory(|bellek| bellek.top_modal_layer().is_some()) || ust_pencere(ctx).is_some() {
		ctx.input_mut(|girdi| girdi.events.push(egui::Event::Key {
			key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
		}));
	} else {
		return false;
	}
	true
}

/// Klavye metnini egui olaylarına çevirir; egui satır sonunu metin değil Enter tuşu olarak bekler.
#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
pub(super) fn klavye_olaylari(metin: &str, olaylar: &mut Vec<egui::Event>) {
	for (i, satir) in metin.split('\n').enumerate() {
		if i > 0 {
			olaylar.extend([true, false].map(|pressed| egui::Event::Key {
				key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE,
			}));
		}
		if !satir.is_empty() { olaylar.push(egui::Event::Text(satir.to_owned())); }
	}
}

#[cfg(test)]
mod geri_testleri {
	use super::*;

	#[test]
	fn klavye_metni_turkce_harfleri_ve_satir_sonunu_korur() {
		let ctx = egui::Context::default();
		let mut metin = String::new();
		for yazi in ["", "", "şığ\nöüç"] {
			let mut events = Vec::new();
			klavye_olaylari(yazi, &mut events);
			ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| { ui.text_edit_multiline(&mut metin).request_focus(); }).textures_delta.clear();
		}
		assert_eq!(metin, "şığ\nöüç");
	}

	#[test]
	fn geri_once_ust_pencereyi_sonra_alttakini_kapatir() {
		let ctx = egui::Context::default();
		let (mut a, mut b, mut soru) = (true, true, true);
		let mut kare = |geri: bool| {
			let mut tuketildi = None;
			let mut cikti = ctx.run_ui(egui::RawInput::default(), |ui| {
				let ctx = ui.ctx();
				if geri { tuketildi = Some(geri_tusu(ctx)); }
				if soru && egui::Modal::new(egui::Id::unique("soru")).show(ctx, |ui| ui.label("?")).should_close() { soru = false; return; }
				if soru { return; }
				if a { pencere(ctx, "A", &mut a).show(ctx, |ui| ui.label("a")); }
				if b { pencere(ctx, "B", &mut b).show(ctx, |ui| ui.label("b")); }
			});
			cikti.textures_delta.clear();
			(tuketildi, soru, a, b)
		};
		for _ in 0..3 { kare(false); }
		assert_eq!(kare(true), (Some(true), false, true, true));
		for _ in 0..3 { kare(false); }
		assert_eq!(kare(true), (Some(true), false, true, false));
		for _ in 0..3 { kare(false); }
		assert_eq!(kare(true), (Some(true), false, false, false), "kapanan B, A'yı engellememeli");
		for _ in 0..3 { kare(false); }
		assert_eq!(kare(true).0, Some(false), "açık bir şey yokken uygulamadan çıkılır");
	}
}

/// Araç pencerelerinin ortak kabuğu: menü çubuğunu örtmeyen ilk konum ve
/// en üstteki pencereyi kapatan Escape.
pub(super) fn pencere<'a>(ctx: &egui::Context, ad: &'a str, acik: &'a mut bool) -> egui::Window<'a> {
	let id = egui::Id::unique(("pencere", ad));
	if escape_kapatir(ctx, id) { *acik = false; }
	let ekran = ctx.content_rect();
	egui::Window::new(ad).id(id).open(acik)
		.default_pos([(ekran.center().x - 260.0).max(ekran.left() + 8.0), ekran.top() + 90.0])
}

/// Pencere açıldığında ilk alana odaklanır; yoksa yazılanlar kısayol sayılırdı.
pub(super) fn ilk_odak(ui: &egui::Ui, yanit: &egui::Response) {
	let (id, simdi) = (yanit.id.with("ilk-odak"), ui.ctx().cumulative_pass_nr());
	let once: Option<u64> = ui.data_mut(|veri| {
		let once = veri.get_temp(id);
		veri.insert_temp(id, simdi);
		once
	});
	if once.is_none_or(|once| once + 2 < simdi) { yanit.request_focus(); }
}

/// Altyazı metin kutusu: etiket renklendirme, Shift+Enter ile satır sonu ve
/// yalın Enter'ı `kisayollari_isle`'ye bırakan ortak kurulum.
pub(super) fn metin_duzenle(
	ui: &mut egui::Ui, metin: &mut String, satir: usize, sozluk: Option<&spellbook::Dictionary>,
	kur: impl for<'a> FnOnce(TextEdit<'a>) -> TextEdit<'a>,
) -> egui::text_edit::TextEditOutput {
	let onceki = TextEdit::load_state(ui.ctx(), metin_kimligi(satir)).and_then(|durum| durum.cursor.char_range());
	let mut boya = |ui: &egui::Ui, metin: &dyn egui::TextBuffer, genislik: f32| renkli_metin(ui, metin.as_str(), genislik, sozluk);
	let kutu = TextEdit::multiline(&mut *metin).id(metin_kimligi(satir))
		.return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter)).layouter(&mut boya);
	let mut cikis = kur(kutu).show(ui);
	// egui sağ tıkta imleci taşır; tık seçimin içindeyse seçim kalır ki
	// menüdeki Kes ve Kopyala onu kullanabilsin.
	if cikis.response.hovered() && ui.input(|girdi| girdi.pointer.button_pressed(egui::PointerButton::Secondary)) {
		if let (Some(eski), Some(yeni)) = (onceki.filter(|eski| !eski.is_empty()), cikis.state.cursor.char_range()) {
			if eski.as_sorted_char_range().contains(&yeni.primary.index) {
				cikis.state.cursor.set_char_range(Some(eski));
				cikis.state.clone().store(ui.ctx(), metin_kimligi(satir));
			}
		}
	}
	// Dokunmatikte basılı tutmak sözcüğü seçer. Parmak kalkana kadar seçim
	// korunur; yoksa en küçük kayma onu imlecin altına kadar kısaltır.
	let tutulan = metin_kimligi(satir).with("basili-secim");
	if cikis.response.long_touched() {
		if let Some(yer) = cikis.response.interact_pointer_pos() {
			let imlec = cikis.galley.cursor_from_pos(yer - cikis.galley_pos);
			let secim = super::klavye::sozcuk(metin, imlec.index.0);
			ui.data_mut(|veri| veri.insert_temp(tutulan, secim));
			// egui odaksız kutuyu yalnız kısa dokunuşta odaklar.
			cikis.response.request_focus();
		}
	}
	if let Some((bas, son)) = ui.data(|veri| veri.get_temp::<(usize, usize)>(tutulan)) {
		cikis.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(bas), egui::text::CCursor::new(son))));
		cikis.state.clone().store(ui.ctx(), metin_kimligi(satir));
		if !ui.input(|girdi| girdi.pointer.any_down()) { ui.data_mut(|veri| veri.remove::<(usize, usize)>(tutulan)); }
	}
	if metin.contains('\n') {
		// ASS satır sonu iki karakterdir; imleç eklenen karakter kadar ilerler.
		if let Some(imlec) = cikis.cursor_range.map(|aralik| aralik.primary.index.0) {
			let ek = metin.chars().take(imlec).filter(|&harf| harf == '\n').count();
			let yeni = egui::text::CCursor::new(imlec + ek);
			cikis.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(yeni)));
			cikis.state.clone().store(ui.ctx(), metin_kimligi(satir));
		}
		let satir_sonu = if ayarlar::acik("Subtitle/Edit Box/Soft Line Break") { "\\n" } else { "\\N" };
		*metin = metin.replace("\r\n", "\n").replace('\n', satir_sonu);
	}
	if cikis.response.has_focus() { super::klavye::metin_bildir(ui.ctx(), metin_kimligi(satir), metin); }
	cikis
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn kare_hizi_ve_damga() {
		assert!((fps_coz("24000/1001").unwrap() - 23.976).abs() < 0.001);
		assert_eq!(fps_coz("25"), Some(25.0));
		assert_eq!(fps_coz("1/0"), None);
		assert_eq!(zaman_damgasi().len(), 19);
	}
}

#[cfg(test)]
mod bagli_testleri {
	use super::Bagli;

	#[test]
	fn videosuz_ses_isareti_soru_sordurmaz() {
		let bagli = |video: &str, ses: &str| Bagli { video: video.into(), ses: ses.into(), ..Default::default() };
		assert!(bagli("", "").bos());
		assert!(bagli("", "?video").bos());
		assert!(!bagli("a.mkv", "?video").bos());
		assert!(!bagli("", "a.wav").bos());
	}
}
