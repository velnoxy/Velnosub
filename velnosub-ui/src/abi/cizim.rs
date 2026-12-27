//! ASSDraw: `\p` çizimlerini düzenleyen pencere. Şekil işlemleri `yol`,
//! satırdaki çizimin yeri `ass_tags` içindedir.

use super::gorsel::{nokta_oku, vektor_isle, VektorKip};
use super::komutlar::satir_koy;
use super::*;
use crate::islemler::Satir;
use crate::yol::{self, Dugum, Nokta};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
enum Alet { Surukle, YeniSekil, Uygula(VektorKip), Serbest, Kutu }

const ALETLER: [(Alet, &str, &str); 9] = [
	(Alet::Surukle, "Sürükle", "Noktaları sürükle; sağ tık noktayı siler"),
	(Alet::YeniSekil, "Yeni şekil", "Tıklanan yerden ayrı bir şekil başlat"),
	(Alet::Uygula(VektorKip::Cizgi), "Çizgi", "Tıklanan yere düz çizgi ekle"),
	(Alet::Uygula(VektorKip::Egri), "Eğri", "Tıklanan yere eğri ekle; sonra denetim noktalarını sürükle"),
	(Alet::Uygula(VektorKip::Ekle), "Nokta ekle", "Tıklanan kenara nokta ekle"),
	(Alet::Uygula(VektorKip::Sil), "Sil", "Tıklanan noktayı sil"),
	(Alet::Uygula(VektorKip::Donustur), "Çizgi / eğri", "Tıklanan kenarı çizgiden eğriye, eğriden çizgiye çevir"),
	(Alet::Serbest, "Serbest", "Basılı tutup serbestçe çiz"),
	(Alet::Kutu, "Şekli dönüştür", "Bütün şekli taşı, ölçekle, döndür. Shift: oranı koru / 15° adım"),
];

/// 100 birimlik hazır şekiller.
const HAZIR: [(&str, &str); 6] = [
	("Kare", "m 0 0 l 100 0 100 100 0 100"),
	("Yuvarlak kare", "m 20 0 l 80 0 b 91 0 100 9 100 20 l 100 80 b 100 91 91 100 80 100 l 20 100 b 9 100 0 91 0 80 l 0 20 b 0 9 9 0 20 0"),
	("Daire", "m 50 0 b 77.61 0 100 22.39 100 50 100 77.61 77.61 100 50 100 22.39 100 0 77.61 0 50 0 22.39 22.39 0 50 0"),
	("Üçgen", "m 50 0 l 100 100 0 100"),
	("Yıldız", "m 50 0 l 61.23 34.55 97.55 34.55 68.16 55.9 79.39 90.45 50 69.1 20.61 90.45 31.84 55.9 2.45 34.55 38.77 34.55"),
	("Kalp", "m 50 100 b 0 60 0 30 0 25 0 10 12 0 25 0 37 0 46 8 50 18 54 8 63 0 75 0 88 0 100 10 100 25 100 30 100 60 50 100"),
];

/// Süren sürükleme. Dönüşümler her karede sürükleme başındaki şekle uygulanır.
#[derive(Clone, Copy)]
enum Tutulan {
	Nokta(usize, usize),
	Tasi(Nokta),
	Olcek { capa: Nokta, tut: Nokta, x: bool, y: bool },
	Dondur { merkez: Nokta, aci: f64 },
}

struct Arka { doku: egui::TextureHandle, yer: Nokta, boy: Nokta, olcek: f64, gorunurluk: f32 }

/// Belgenin kopyasında açılan libass; asıl belgenin videodaki çizimini etkilemez.
struct Onizleme { h: c_int, boyut: [usize; 2], betik: Nokta, cizilen: Vec<Dugum>, doku: Option<egui::TextureHandle>, alan: (Nokta, Nokta) }

impl Drop for Onizleme {
	fn drop(&mut self) {
		unsafe {
			velnosub_abi_render_close(self.h);
			velnosub_abi_close(self.h);
		}
	}
}

impl Onizleme {
	fn ac(belge: c_int) -> Result<Self, String> {
		let h = unsafe { velnosub_abi_snapshot(belge) };
		if h < 0 { return Err(last_error()); }
		// Hata yollarında kopyayı Drop kapatır.
		let mut oniz = Self { h, boyut: [0; 2], betik: (0.0, 0.0), cizilen: Vec::new(), doku: None, alan: Default::default() };
		let (mut gen, mut yuk) = (0, 0);
		if unsafe { velnosub_abi_script_size(h, &mut gen, &mut yuk) } != 0 || gen < 1 || yuk < 1 { return Err(last_error()); }
		oniz.betik = (f64::from(gen), f64::from(yuk));
		let oran = 1024.0 / oniz.betik.0.max(oniz.betik.1);
		oniz.boyut = [oniz.betik.0, oniz.betik.1].map(|boy| (boy * oran).round().max(1.0) as usize);
		satir_koy(h, 0, &Satir { son: 3_600_000, stil: "Default".into(), ..Default::default() })?;
		let font = CString::new(std::env::var("VELNOSUB_FONT").unwrap_or_else(|_| "./DejaVuSans.ttf".into())).map_err(|hata| hata.to_string())?;
		if unsafe { velnosub_abi_render_open(h, oniz.boyut[0] as c_int, oniz.boyut[1] as c_int, font.as_ptr(), c"Default".as_ptr()) } != 0 {
			return Err(last_error());
		}
		Ok(oniz)
	}

	fn ciz(&mut self, ctx: &egui::Context, sekil: &[Dugum]) -> Result<(), String> {
		if self.cizilen == sekil { return Ok(()); }
		self.cizilen = sekil.to_vec();
		self.doku = None;
		let Some((a, b)) = yol::kutu(sekil) else { return Ok(()) };
		// Şekil kareyi dolduracak kadar büyütülür; küçük şekiller de keskin görünür.
		let pay = self.betik.0.min(self.betik.1) * 0.02;
		let kat = ((self.betik.0 - 2.0 * pay) / (b.0 - a.0).max(0.01)).min((self.betik.1 - 2.0 * pay) / (b.1 - a.1).max(0.01));
		let mut buyuk = sekil.to_vec();
		yol::cevir(&mut buyuk, |p| ((p.0 - a.0) * kat + pay, (p.1 - a.1) * kat + pay));
		let metin = format!(r"{{\an7\pos(0,0)\fscx100\fscy100\frx0\fry0\frz0\fax0\fay0\bord0\shad0\blur0\be0\1c&HFFFFFF&\alpha&H00&\p1}}{}", yol::cizim_yaz(&buyuk, 1.0));
		let mut tampon = vec![0; self.boyut[0] * self.boyut[1] * 4];
		satir_metin_cek(self.h, 0, &metin, 0, &mut tampon)?;
		let resim = egui::ColorImage::from_rgba_unmultiplied(self.boyut, &tampon);
		self.doku = Some(ctx.load_texture("cizim-onizleme", resim, egui::TextureOptions::LINEAR));
		let sol = (a.0 - pay / kat, a.1 - pay / kat);
		self.alan = (sol, (sol.0 + self.betik.0 / kat, sol.1 + self.betik.1 / kat));
		Ok(())
	}
}

pub(super) struct CizimPenceresi {
	/// Açıldığı satırın kimliği ve o andaki metni.
	satir: Option<(c_int, String)>,
	/// Satır sırası; yalnız başlıkta gösterilir.
	sira: usize,
	/// Çizimin videodaki başlangıcı; video karesi buna göre yerleşir.
	konum: Nokta,
	yol: Vec<Dugum>,
	ilk: Vec<Dugum>,
	metin: String,
	/// Çözülemeyen (B-spline ya da bozuk) çizim: düzenleme kapalıdır.
	kilitli: bool,
	metin_hata: bool,
	metin_adimi: bool,
	gecmis: Vec<Vec<Dugum>>,
	ileri: Vec<Vec<Dugum>>,
	alet: Alet,
	yumusak: bool,
	otur: bool,
	izgara: f64,
	kose: Nokta,
	olcek: f64,
	sigdir: bool,
	/// Yeni arka plan bir kez tümüyle gösterilir.
	arka_sigdir: bool,
	tutulan: Option<Tutulan>,
	once: Vec<Dugum>,
	serbest: Vec<Nokta>,
	aci: f64,
	yuzde: f64,
	arka: Option<Arka>,
	arka_bekleyen: Option<String>,
	onizle: bool,
	oniz: Option<Onizleme>,
	kitaplik: Vec<(String, String)>,
	yeni_ad: String,
	bilgi: String,
	kapat_sor: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Istek { Yok, Yaz, Kapat, ArkaResim, ArkaVideo }

fn kitaplik_dosyasi() -> Option<PathBuf> { Some(ayarlar::kullanici_klasoru()?.join("cizimler.txt")) }

/// Her satır `ad<TAB>çizim`; çözülemeyen satırlar atlanır.
fn kitaplik_coz(metin: &str) -> Vec<(String, String)> {
	metin.lines().filter_map(|satir| satir.split_once('\t'))
		.filter(|(ad, cizim)| !ad.trim().is_empty() && yol::cizim_coz(cizim, 1.0).is_some())
		.map(|(ad, cizim)| (ad.trim().to_owned(), cizim.trim().to_owned())).collect()
}

fn kitaplik_yaz(sekiller: &[(String, String)]) -> String {
	sekiller.iter().map(|(ad, cizim)| format!("{ad}\t{cizim}\n")).collect()
}

fn kitaplik_kaydet(sekiller: &[(String, String)]) -> Result<(), String> {
	let dosya = kitaplik_dosyasi().ok_or("Kullanıcı klasörü bulunamadı")?;
	// Yarım yazma eski kitaplığı bozmasın.
	let gecici = dosya.with_extension("yeni");
	std::fs::write(&gecici, kitaplik_yaz(sekiller)).and_then(|()| std::fs::rename(&gecici, &dosya)).map_err(|hata| hata.to_string())
}

fn noktalar(dugum: &Dugum) -> &[Nokta] {
	match dugum {
		Dugum::Tasi(p) | Dugum::Cizgi(p) => std::slice::from_ref(p),
		Dugum::Egri(p) => p,
	}
}

fn nokta_yaz(dugum: &mut Dugum, sira: usize, p: Nokta) {
	match dugum {
		Dugum::Tasi(q) | Dugum::Cizgi(q) => *q = p,
		Dugum::Egri(q) => q[sira] = p,
	}
}

fn dondur(p: Nokta, merkez: Nokta, aci: f64) -> Nokta {
	let (sin, cos) = aci.sin_cos();
	let (x, y) = (p.0 - merkez.0, p.1 - merkez.1);
	(merkez.0 + x * cos - y * sin, merkez.1 + x * sin + y * cos)
}

/// Kutu tutamağı sürüklenince eksenlerin ölçek katları.
fn olcek_katlari(capa: Nokta, tut: Nokta, p: Nokta, (x, y): (bool, bool), oranli: bool) -> Nokta {
	let kat = |acik: bool, c: f64, t: f64, p: f64| {
		if !acik || (t - c).abs() < 1e-6 { return 1.0; }
		let kat = (p - c) / (t - c);
		// Sıfıra ezilen şekil geri büyütülemez.
		if kat.abs() < 0.01 { 0.01f64.copysign(kat) } else { kat }
	};
	let katlar = (kat(x, capa.0, tut.0, p.0), kat(y, capa.1, tut.1, p.1));
	if !oranli { return katlar; }
	let en = if x && (!y || katlar.0.abs() >= katlar.1.abs()) { katlar.0 } else { katlar.1 };
	(en, en)
}

impl CizimPenceresi {
	fn yeni() -> Self {
		let kitaplik = kitaplik_dosyasi().and_then(|dosya| std::fs::read_to_string(dosya).ok()).map(|metin| kitaplik_coz(&metin)).unwrap_or_default();
		Self {
			satir: None, sira: 0, konum: (0.0, 0.0), yol: Vec::new(), ilk: Vec::new(), metin: String::new(), kilitli: false,
			metin_hata: false, metin_adimi: false, gecmis: Vec::new(), ileri: Vec::new(), alet: Alet::Uygula(VektorKip::Cizgi),
			yumusak: false, otur: true, izgara: 10.0, kose: (-10.0, -10.0), olcek: 3.0, sigdir: true, arka_sigdir: false, tutulan: None, once: Vec::new(),
			serbest: Vec::new(), aci: 90.0, yuzde: 100.0, arka: None, arka_bekleyen: None, onizle: false, oniz: None, kitaplik,
			yeni_ad: String::new(), bilgi: String::new(), kapat_sor: false,
		}
	}

	fn degisti(&self) -> bool { self.yol != self.ilk }

	/// Değişikliği geçmişe ekler ve metni yeniler; değişiklik yoksa bir şey yapmaz.
	fn adim(&mut self, eski: Vec<Dugum>) {
		if eski == self.yol { return; }
		self.gecmis.push(eski);
		if self.gecmis.len() > 200 { self.gecmis.remove(0); }
		self.ileri.clear();
		self.metni_yenile();
	}

	fn metni_yenile(&mut self) {
		self.metin = yol::cizim_yaz(&self.yol, 1.0);
		self.metin_hata = false;
		self.metin_adimi = false;
		self.kapat_sor = false;
	}

	fn geri(&mut self, ileri: bool) {
		let (al, koy) = if ileri { (&mut self.ileri, &mut self.gecmis) } else { (&mut self.gecmis, &mut self.ileri) };
		let Some(eski) = al.pop() else { return };
		koy.push(std::mem::replace(&mut self.yol, eski));
		self.tutulan = None;
		self.metni_yenile();
	}

	fn degistir(&mut self, is: impl FnOnce(&mut Vec<Dugum>)) {
		let eski = self.yol.clone();
		is(&mut self.yol);
		self.adim(eski);
	}

	fn oturt(&self, p: Nokta) -> Nokta {
		if !self.otur { return p; }
		let yuvarla = |v: f64| (v / self.izgara).round() * self.izgara;
		(yuvarla(p.0), yuvarla(p.1))
	}

	fn sekil_ekle(&mut self, cizim: &str) {
		let Some(mut sekil) = yol::cizim_coz(cizim, 1.0) else { return };
		if self.yol.is_empty() {
			self.sigdir = true;
		} else if let (Some((a, _)), Some((eski_a, eski_b))) = (yol::kutu(&sekil), yol::kutu(&self.yol)) {
			// Üst üste binmesin: var olan şeklin sağına konur.
			yol::cevir(&mut sekil, |p| (p.0 - a.0 + eski_b.0 + 10.0, p.1 - a.1 + eski_a.1));
			self.sigdir = true;
		}
		self.degistir(|yol| yol.extend(sekil));
		self.alet = Alet::Kutu;
	}

	fn arka_ac(&mut self, ctx: &egui::Context, dosya: &str) -> Result<(), String> {
		let mut resim = image::ImageReader::open(dosya).and_then(image::ImageReader::with_guessed_format)
			.map_err(|hata| hata.to_string())?.decode().map_err(|hata| hata.to_string())?;
		let boy = (f64::from(resim.width()), f64::from(resim.height()));
		let sinir = ctx.input(|girdi| girdi.max_texture_side).min(4096) as u32;
		if resim.width().max(resim.height()) > sinir { resim = resim.thumbnail(sinir, sinir); }
		let resim = resim.to_rgba8();
		let boyut = [resim.width() as usize, resim.height() as usize];
		self.arka_koy(ctx, egui::ColorImage::from_rgba_unmultiplied(boyut, resim.as_raw()), (0.0, 0.0), boy);
		Ok(())
	}

	fn arka_koy(&mut self, ctx: &egui::Context, resim: egui::ColorImage, yer: Nokta, boy: Nokta) {
		let doku = ctx.load_texture("cizim-arka", resim, egui::TextureOptions::LINEAR);
		self.arka = Some(Arka { doku, yer, boy, olcek: 100.0, gorunurluk: 0.5 });
		self.sigdir = true;
		self.arka_sigdir = true;
	}

	// ---- çizim alanı ----

	fn alan(&mut self, ui: &mut egui::Ui) {
		let (yanit, ciz) = ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
		let alan = yanit.rect;
		if alan.width() < 4.0 || alan.height() < 4.0 { return; }
		if std::mem::take(&mut self.sigdir) { self.gorunumu_sigdir(alan); }

		// Yakınlaştırma imlecin altındaki noktayı sabit tutar.
		if let Some(imlec) = yanit.hover_pos() {
			let kat = ui.input(|girdi| f64::from(girdi.zoom_delta()) * f64::from(girdi.smooth_scroll_delta().y * 0.004).exp());
			let yeni = (self.olcek * kat).clamp(0.02, 200.0);
			let uzak = (f64::from(imlec.x - alan.left()), f64::from(imlec.y - alan.top()));
			self.kose.0 += uzak.0 / self.olcek - uzak.0 / yeni;
			self.kose.1 += uzak.1 / self.olcek - uzak.1 / yeni;
			self.olcek = yeni;
		}
		if yanit.dragged_by(egui::PointerButton::Middle) {
			let kayma = yanit.drag_delta();
			self.kose.0 -= f64::from(kayma.x) / self.olcek;
			self.kose.1 -= f64::from(kayma.y) / self.olcek;
		}

		if !self.kilitli { self.girdi(ui, &yanit); }

		let (kose, olcek) = (self.kose, self.olcek);
		let ekran = |p: Nokta| egui::pos2(alan.left() + ((p.0 - kose.0) * olcek) as f32, alan.top() + ((p.1 - kose.1) * olcek) as f32);
		let gorsel = ui.visuals();
		let (soluk, vurgu, yazi) = (gorsel.widgets.noninteractive.bg_stroke.color, gorsel.selection.bg_fill, gorsel.text_color());
		ciz.rect_filled(alan, 0.0, gorsel.extreme_bg_color);
		let butun = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
		if let Some(arka) = &self.arka {
			let kat = arka.olcek / 100.0;
			let kutu = egui::Rect::from_two_pos(ekran(arka.yer), ekran((arka.yer.0 + arka.boy.0 * kat, arka.yer.1 + arka.boy.1 * kat)));
			ciz.image(arka.doku.id(), kutu, butun, Color32::WHITE.gamma_multiply(arka.gorunurluk));
		}
		// Resmin üstünde soluk çizgi görünmez.
		self.izgarayi_ciz(&ciz, alan, if self.arka.is_some() { yazi.gamma_multiply(0.45) } else { soluk }, yazi);
		if let Some(oniz) = self.oniz.as_ref().filter(|_| self.onizle) {
			if let Some(doku) = &oniz.doku {
				ciz.image(doku.id(), egui::Rect::from_two_pos(ekran(oniz.alan.0), ekran(oniz.alan.1)), butun, vurgu.gamma_multiply(0.8));
			}
		}

		let kalem = egui::Stroke::new(1.5, yazi);
		for cizgi in yol::cizgiler(&self.yol) {
			let (ilk, son) = (ekran(cizgi[0]), ekran(cizgi[cizgi.len() - 1]));
			if cizgi.len() > 2 && ilk.distance(son) > 0.5 { ciz.extend(egui::Shape::dashed_line(&[son, ilk], egui::Stroke::new(1.0, yazi.gamma_multiply(0.6)), 5.0, 4.0)); }
			ciz.add(egui::Shape::line(cizgi.into_iter().map(ekran).collect(), kalem));
		}
		if self.serbest.len() > 1 { ciz.add(egui::Shape::line(self.serbest.iter().map(|&p| ekran(p)).collect(), egui::Stroke::new(1.5, vurgu))); }
		if self.alet == Alet::Kutu {
			if let Some((kutu, tutamaclar, donus)) = self.kutu_tutamaclari() {
				ciz.rect_stroke(egui::Rect::from_two_pos(ekran(kutu.0), ekran(kutu.1)), 0.0, egui::Stroke::new(1.0, vurgu), egui::StrokeKind::Middle);
				for (p, ..) in tutamaclar { ciz.rect_filled(egui::Rect::from_center_size(ekran(p), egui::vec2(9.0, 9.0)), 1.0, vurgu); }
				ciz.line_segment([ekran(((kutu.0.0 + kutu.1.0) / 2.0, kutu.0.1)), ekran(donus)], egui::Stroke::new(1.0, vurgu));
				ciz.circle_filled(ekran(donus), 5.5, vurgu);
			}
		} else {
			let mut onceki = None;
			for dugum in &self.yol {
				if let (Dugum::Egri([a, b, c]), Some(bas)) = (dugum, onceki) {
					let ince = egui::Stroke::new(1.0, vurgu.gamma_multiply(0.7));
					ciz.line_segment([ekran(bas), ekran(*a)], ince);
					ciz.line_segment([ekran(*c), ekran(*b)], ince);
					for p in [a, b] { ciz.circle(ekran(*p), 4.0, gorsel.extreme_bg_color, egui::Stroke::new(1.5, vurgu)); }
				}
				let renk = if matches!(dugum, Dugum::Tasi(_)) { gorsel.warn_fg_color } else { vurgu };
				ciz.rect_filled(egui::Rect::from_center_size(ekran(dugum.son()), egui::vec2(8.0, 8.0)), 1.0, renk);
				onceki = Some(dugum.son());
			}
		}
		if let Some(imlec) = yanit.hover_pos() {
			let p = self.oturt(self.betik(alan, imlec));
			if matches!(self.alet, Alet::Uygula(VektorKip::Cizgi | VektorKip::Egri)) && !self.kilitli {
				if let Some(son) = self.yol.last() { ciz.line_segment([ekran(son.son()), ekran(p)], egui::Stroke::new(1.0, vurgu.gamma_multiply(0.6))); }
				ciz.circle_stroke(ekran(p), 4.0, egui::Stroke::new(1.0, vurgu));
			}
			ciz.text(alan.right_bottom() - egui::vec2(8.0, 6.0), egui::Align2::RIGHT_BOTTOM, format!("{:.1}, {:.1}", p.0, p.1), egui::FontId::monospace(12.0), yazi);
		}
	}

	fn betik(&self, alan: egui::Rect, p: egui::Pos2) -> Nokta {
		(self.kose.0 + f64::from(p.x - alan.left()) / self.olcek, self.kose.1 + f64::from(p.y - alan.top()) / self.olcek)
	}

	fn gorunumu_sigdir(&mut self, alan: egui::Rect) {
		let sekil = yol::kutu(&self.yol);
		let arkayla = std::mem::take(&mut self.arka_sigdir) || sekil.is_none();
		let arka = self.arka.as_ref().filter(|_| arkayla).map(|arka| {
			let kat = arka.olcek / 100.0;
			(arka.yer, (arka.yer.0 + arka.boy.0 * kat, arka.yer.1 + arka.boy.1 * kat))
		});
		let (a, b) = match (sekil, arka) {
			(Some((a, b)), Some((c, d))) => ((a.0.min(c.0), a.1.min(c.1)), (b.0.max(d.0), b.1.max(d.1))),
			(kutu, None) | (None, kutu) => kutu.unwrap_or(((0.0, 0.0), (100.0, 100.0))),
		};
		let (gen, yuk) = (f64::from(alan.width()), f64::from(alan.height()));
		self.olcek = (gen * 0.8 / (b.0 - a.0).max(1.0)).min(yuk * 0.75 / (b.1 - a.1).max(1.0)).clamp(0.02, 200.0);
		self.kose = ((a.0 + b.0 - gen / self.olcek) / 2.0, (a.1 + b.1 - yuk / self.olcek) / 2.0);
	}

	fn izgarayi_ciz(&self, ciz: &egui::Painter, alan: egui::Rect, soluk: Color32, yazi: Color32) {
		let mut adim = self.izgara;
		while adim * self.olcek < 9.0 { adim *= 5.0; }
		let bit = self.betik(alan, alan.right_bottom());
		let sira = |bas: f64, son: f64| ((bas / adim).ceil() as i64..=(son / adim).floor() as i64).map(move |i| (i, i as f64 * adim));
		let kalem = |i: i64| match i {
			0 => egui::Stroke::new(1.5, yazi.gamma_multiply(0.6)),
			i if i % 5 == 0 => egui::Stroke::new(1.0, soluk),
			_ => egui::Stroke::new(1.0, soluk.gamma_multiply(0.45)),
		};
		for (i, x) in sira(self.kose.0, bit.0) { ciz.vline(alan.left() + ((x - self.kose.0) * self.olcek) as f32, alan.y_range(), kalem(i)); }
		for (i, y) in sira(self.kose.1, bit.1) { ciz.hline(alan.x_range(), alan.top() + ((y - self.kose.1) * self.olcek) as f32, kalem(i)); }
	}

	/// Kutu, (tutamaç, karşı köşe, x, y) listesi ve döndürme tutamacı.
	#[allow(clippy::type_complexity)]
	fn kutu_tutamaclari(&self) -> Option<((Nokta, Nokta), Vec<(Nokta, Nokta, bool, bool)>, Nokta)> {
		let (a, b) = yol::kutu(&self.yol)?;
		let xs = [a.0, (a.0 + b.0) / 2.0, b.0];
		let ys = [a.1, (a.1 + b.1) / 2.0, b.1];
		let mut liste = Vec::new();
		for i in 0..3 {
			for j in 0..3 {
				if (i, j) != (1, 1) { liste.push(((xs[i], ys[j]), (xs[2 - i], ys[2 - j]), i != 1, j != 1)); }
			}
		}
		Some(((a, b), liste, (xs[1], a.1 - 28.0 / self.olcek)))
	}

	fn girdi(&mut self, ui: &egui::Ui, yanit: &egui::Response) {
		let alan = yanit.rect;
		let sol = egui::PointerButton::Primary;
		let (basilan, shift) = ui.input(|girdi| (girdi.pointer.press_origin(), girdi.modifiers.shift));
		let yakin = 9.0 / self.olcek;
		let uzak = |a: Nokta, b: Nokta| (a.0 - b.0).hypot(a.1 - b.1);
		if yanit.drag_started_by(sol) {
			if let Some(p) = basilan.map(|p| self.betik(alan, p)) {
				self.once.clone_from(&self.yol);
				match self.alet {
					Alet::Surukle => {
						self.tutulan = self.yol.iter().enumerate()
							.flat_map(|(i, dugum)| noktalar(dugum).iter().enumerate().map(move |(j, &q)| (i, j, uzak(p, q))))
							.filter(|&(.., d)| d <= yakin).min_by(|a, b| a.2.total_cmp(&b.2)).map(|(i, j, _)| Tutulan::Nokta(i, j));
					}
					Alet::Kutu => if let Some(((a, b), tutamaclar, donus)) = self.kutu_tutamaclari() {
						let merkez = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
						self.tutulan = if uzak(p, donus) <= yakin {
							Some(Tutulan::Dondur { merkez, aci: (p.1 - merkez.1).atan2(p.0 - merkez.0) })
						} else {
							tutamaclar.into_iter().filter(|(q, ..)| uzak(p, *q) <= yakin).min_by(|a, b| uzak(p, a.0).total_cmp(&uzak(p, b.0)))
								.map(|(tut, capa, x, y)| Tutulan::Olcek { capa, tut, x, y })
								.or_else(|| (p.0 >= a.0 - yakin && p.0 <= b.0 + yakin && p.1 >= a.1 - yakin && p.1 <= b.1 + yakin).then_some(Tutulan::Tasi(p)))
						};
					},
					Alet::Serbest => self.serbest = vec![p],
					_ => {}
				}
			}
		}
		let imlec = yanit.interact_pointer_pos().map(|p| self.betik(alan, p));
		if let (true, Some(p)) = (yanit.dragged_by(sol), imlec) {
			if !self.serbest.is_empty() { self.serbest.push(p); }
			let hedef = self.oturt(p);
			if let Some(tutulan) = self.tutulan {
				let mut yeni = self.once.clone();
				match tutulan {
					Tutulan::Nokta(i, j) => nokta_yaz(&mut yeni[i], j, hedef),
					Tutulan::Tasi(bas) => {
						let d = self.oturt((p.0 - bas.0, p.1 - bas.1));
						yol::cevir(&mut yeni, |q| (q.0 + d.0, q.1 + d.1));
					}
					Tutulan::Olcek { capa, tut, x, y } => {
						let kat = olcek_katlari(capa, tut, hedef, (x, y), shift);
						yol::cevir(&mut yeni, |q| (capa.0 + (q.0 - capa.0) * kat.0, capa.1 + (q.1 - capa.1) * kat.1));
					}
					Tutulan::Dondur { merkez, aci } => {
						let mut fark = (p.1 - merkez.1).atan2(p.0 - merkez.0) - aci;
						if shift { let adim = 15f64.to_radians(); fark = (fark / adim).round() * adim; }
						yol::cevir(&mut yeni, |q| dondur(q, merkez, fark));
					}
				}
				self.yol = yeni;
			}
		}
		let birakildi = yanit.drag_stopped_by(sol);
		if birakildi {
			if !self.serbest.is_empty() {
				let cizgi = std::mem::take(&mut self.serbest);
				let sekil = yol::serbest(&cizgi, 2.0 / self.olcek, self.yumusak);
				self.degistir(|yol| yol.extend(sekil));
			} else if self.tutulan.take().is_some() {
				let eski = std::mem::take(&mut self.once);
				self.adim(eski);
			}
		}
		// Çizerken hafif kayan tıklama da nokta koyar.
		let tiklama = if yanit.clicked_by(sol) || birakildi { imlec } else { None };
		if let Some(p) = tiklama {
			let hedef = self.oturt(p);
			match self.alet {
				Alet::YeniSekil => {
					self.degistir(|yol| {
						if matches!(yol.last(), Some(Dugum::Tasi(_))) { yol.pop(); }
						yol.push(Dugum::Tasi(hedef));
					});
					self.alet = Alet::Uygula(VektorKip::Cizgi);
				}
				Alet::Uygula(kip) => {
					let p = if matches!(kip, VektorKip::Cizgi | VektorKip::Egri) { hedef } else { p };
					self.degistir(|yol| { vektor_isle(yol, kip, p, yakin); });
				}
				_ => {}
			}
		}
		if let (true, Alet::Surukle, Some(p)) = (yanit.secondary_clicked(), self.alet, imlec) {
			self.degistir(|yol| { vektor_isle(yol, VektorKip::Sil, p, yakin); });
		}
	}

	// ---- paneller ----

	fn arac_cubugu(&mut self, ui: &mut egui::Ui) {
		ui.add_enabled_ui(!self.kilitli, |ui| ui.horizontal_wrapped(|ui| {
			for (alet, ad, ipucu) in ALETLER {
				if ui.selectable_label(self.alet == alet, ad).on_hover_text(ipucu).clicked() { self.alet = alet; }
			}
			if self.alet == Alet::Serbest { ui.checkbox(&mut self.yumusak, "Yumuşak"); }
		}));
		ui.horizontal_wrapped(|ui| {
			if ui.add_enabled(!self.gecmis.is_empty(), egui::Button::new(format!("{} Geri al", ikon::UNDO))).clicked() { self.geri(false); }
			if ui.add_enabled(!self.ileri.is_empty(), egui::Button::new(format!("{} Yinele", ikon::REDO))).clicked() { self.geri(true); }
			ui.separator();
			if ui.button("Sığdır").on_hover_text("Şeklin tamamını göster").clicked() { self.sigdir = true; }
			ui.checkbox(&mut self.otur, "Izgaraya otur");
			ui.add(egui::DragValue::new(&mut self.izgara).range(1.0..=100.0).speed(0.2).fixed_decimals(0)).on_hover_text("Izgara aralığı");
			ui.separator();
			ui.checkbox(&mut self.onizle, "Önizle").on_hover_text("Şekli altyazı motoruyla dolu göster");
			ui.label(RichText::new("Tekerlek yakınlaştırır, orta tuş kaydırır").weak());
		});
	}

	fn yan_panel(&mut self, ui: &mut egui::Ui, video: bool, istek: &mut Istek) {
		ui.strong("Kitaplık");
		let mut eklenecek = None;
		ui.add_enabled_ui(!self.kilitli, |ui| ui.horizontal_wrapped(|ui| {
			for (ad, cizim) in HAZIR { if ui.button(ad).clicked() { eklenecek = Some(cizim.to_owned()); } }
		}));
		let mut silinecek = None;
		for (i, (ad, cizim)) in self.kitaplik.iter().enumerate() {
			let yanit = ui.add_enabled(!self.kilitli, egui::Button::new(ad)).on_hover_text("Ekle; sağ tık: kitaplıktan sil");
			if yanit.clicked() { eklenecek = Some(cizim.clone()); }
			yanit.context_menu(|ui| if ui.button("Kitaplıktan sil").clicked() { silinecek = Some(i); ui.close(); });
		}
		if let Some(cizim) = eklenecek { self.sekil_ekle(&cizim); }
		if let Some(i) = silinecek {
			let mut yeni = self.kitaplik.clone();
			let (ad, _) = yeni.remove(i);
			self.kitaplik_degistir(yeni, format!("“{ad}” kitaplıktan silindi"));
		}
		ui.horizontal(|ui| {
			ui.add(TextEdit::singleline(&mut self.yeni_ad).hint_text("Şekil adı").desired_width(110.0));
			let ad = self.yeni_ad.replace('\t', " ").trim().to_owned();
			let var = self.kitaplik.iter().any(|(eski, _)| *eski == ad);
			let yanit = ui.add_enabled(!ad.is_empty() && !var && !self.yol.is_empty() && !self.kilitli, egui::Button::new("Kaydet"));
			if yanit.on_disabled_hover_text(if var { "Bu ad kitaplıkta var" } else { "Ad ver ve bir şekil çiz" }).clicked() {
				let mut yeni = self.kitaplik.clone();
				yeni.push((ad.clone(), yol::cizim_yaz(&self.yol, 1.0)));
				self.yeni_ad.clear();
				self.kitaplik_degistir(yeni, format!("“{ad}” kitaplığa eklendi"));
			}
		});
		ui.separator();
		ui.strong("Bütün şekil");
		ui.add_enabled_ui(!self.yol.is_empty() && !self.kilitli, |ui| {
			let merkez = yol::kutu(&self.yol).map_or((0.0, 0.0), |(a, b)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
			ui.horizontal_wrapped(|ui| {
				if ui.button("Yatay aynala").clicked() { self.degistir(|yol| yol::cevir(yol, |p| (2.0 * merkez.0 - p.0, p.1))); }
				if ui.button("Dikey aynala").clicked() { self.degistir(|yol| yol::cevir(yol, |p| (p.0, 2.0 * merkez.1 - p.1))); }
				if ui.button("0,0'a taşı").on_hover_text("Sol üst köşeyi başlangıca getir").clicked() {
					if let Some((a, _)) = yol::kutu(&self.yol) { self.degistir(|yol| yol::cevir(yol, |p| (p.0 - a.0, p.1 - a.1))); self.sigdir = true; }
				}
			});
			ui.horizontal(|ui| {
				ui.add(egui::DragValue::new(&mut self.aci).range(-360.0..=360.0).suffix("°"));
				let aci = self.aci.to_radians();
				if ui.button("Döndür").clicked() { self.degistir(|yol| yol::cevir(yol, |p| dondur(p, merkez, aci))); }
			});
			ui.horizontal(|ui| {
				ui.add(egui::DragValue::new(&mut self.yuzde).range(1.0..=10000.0).suffix(" %"));
				let kat = self.yuzde / 100.0;
				if ui.button("Ölçekle").clicked() {
					self.degistir(|yol| yol::cevir(yol, |p| (merkez.0 + (p.0 - merkez.0) * kat, merkez.1 + (p.1 - merkez.1) * kat)));
				}
			});
		});
		ui.separator();
		ui.strong("Arka plan");
		ui.horizontal_wrapped(|ui| {
			if ui.button("Resim aç…").clicked() { *istek = Istek::ArkaResim; }
			if ui.add_enabled(video, egui::Button::new("Video karesi")).on_disabled_hover_text("Önce bir video aç").clicked() { *istek = Istek::ArkaVideo; }
			if self.arka.is_some() && ui.button("Kaldır").clicked() { self.arka = None; }
		});
		if let Some(arka) = &mut self.arka {
			ui.add(egui::Slider::new(&mut arka.gorunurluk, 0.05..=1.0).text("Görünürlük").show_value(false));
			ui.horizontal(|ui| {
				ui.add(egui::DragValue::new(&mut arka.yer.0).prefix("x ").max_decimals(1));
				ui.add(egui::DragValue::new(&mut arka.yer.1).prefix("y ").max_decimals(1));
				ui.add(egui::DragValue::new(&mut arka.olcek).range(1.0..=2000.0).suffix(" %"));
			});
		}
	}

	fn kitaplik_degistir(&mut self, yeni: Vec<(String, String)>, bilgi: String) {
		match kitaplik_kaydet(&yeni) {
			Ok(()) => { self.kitaplik = yeni; self.bilgi = bilgi; }
			Err(hata) => self.bilgi = format!("Kitaplık kaydedilemedi: {hata}"),
		}
	}

	fn alt_panel(&mut self, ui: &mut egui::Ui, yeni_satir: bool, istek: &mut Istek) {
		if self.kilitli {
			ui.colored_label(ui.visuals().warn_fg_color, "Bu çizim düzenlenemiyor (B-spline komutları ya da bozuk metin). Satır değiştirilmedi.");
		}
		let yanit = ScrollArea::vertical().id_salt("cizim-metni").max_height(66.0).show(ui, |ui| {
			ui.add(TextEdit::multiline(&mut self.metin).font(egui::TextStyle::Monospace).desired_rows(2).desired_width(f32::INFINITY).hint_text("m 0 0 l 100 0 100 100"))
		}).inner;
		if yanit.changed() { self.metinden(); }
		if yanit.lost_focus() { self.metin_adimi = false; }
		if self.metin_hata && !self.kilitli { ui.colored_label(ui.visuals().error_fg_color, "Çizim metni çözülemedi; son geçerli şekil gösteriliyor."); }
		ui.horizontal_wrapped(|ui| {
			if ui.add_enabled(!self.metin.is_empty(), egui::Button::new(format!("{} Kopyala", ikon::COPY))).clicked() {
				ui.ctx().copy_text(self.metin.clone());
				self.bilgi = "Çizim panoya kopyalandı".into();
			}
			let hazir = !self.yol.is_empty() && !self.kilitli && !self.metin_hata;
			let ad = if yeni_satir { "Yeni satıra yaz" } else { "Satıra yaz" };
			let ipucu = if yeni_satir { "Var olan metin silinmez; çizim altına yeni satır olarak eklenir" } else { "Yalnız çizimi değiştirir, etiketlere dokunmaz" };
			let vurgu = ui.visuals().selection;
			if ui.add_enabled(hazir, egui::Button::new(RichText::new(ad).color(vurgu.stroke.color)).fill(vurgu.bg_fill)).on_hover_text(ipucu).clicked() { *istek = Istek::Yaz; }
			if self.kapat_sor {
				ui.colored_label(ui.visuals().warn_fg_color, "Çizim satıra yazılmadı.");
				if ui.button("Yazmadan kapat").clicked() { *istek = Istek::Kapat; }
				if ui.button("Çizime dön").clicked() { self.kapat_sor = false; }
			} else if ui.button("Vazgeç").clicked() {
				self.kapatmayi_iste(istek);
			}
			ui.label(RichText::new(&self.bilgi).weak());
		});
	}

	fn kapatmayi_iste(&mut self, istek: &mut Istek) {
		if self.degisti() { self.kapat_sor = true; } else { *istek = Istek::Kapat; }
	}

	/// Elle yazılan metni şekle çevirir; bir odaklanma tek geri alma adımıdır.
	fn metinden(&mut self) {
		let yeni = if self.metin.trim().is_empty() { Some(Vec::new()) } else { yol::cizim_coz(&self.metin, 1.0) };
		self.metin_hata = yeni.is_none();
		let Some(yeni) = yeni else { return };
		self.kilitli = false;
		if yeni == self.yol { return; }
		let eski = std::mem::replace(&mut self.yol, yeni);
		if !std::mem::replace(&mut self.metin_adimi, true) { self.gecmis.push(eski); }
		self.ileri.clear();
	}
}

impl GridApp {
	pub(super) fn cizim_ac(&mut self) {
		if self.ek.cizim.is_some() { return; }
		let mut c = CizimPenceresi::yeni();
		if let Some((i, satir)) = self.secili.and_then(|i| Some((i, self.rows.get(i)?))) {
			c.satir = Some((satir.id, satir.text.clone()));
			c.sira = i + 1;
			if let Some((aralik, p)) = ass_tags::cizim_bul(&satir.text) {
				let ham = satir.text[aralik].trim();
				match yol::cizim_coz(ham, ass_tags::cizim_carpani(p)) {
					Some(sekil) => {
						c.yol = sekil;
						c.ilk.clone_from(&c.yol);
						c.metni_yenile();
						c.alet = Alet::Surukle;
					}
					None => { c.metin = ham.to_owned(); c.kilitli = true; }
				}
				let hiza = ass_tags::etiket_al(&satir.text, "an").and_then(|deger| deger.trim().parse().ok()).unwrap_or_else(|| self.satir_hiza(i));
				if let (7, Some(konum)) = (hiza, nokta_oku(&satir.text, "pos")) { c.konum = konum; }
			}
		}
		self.ek.cizim = Some(Box::new(c));
	}

	/// Çizimin yazılacağı satır; pencere açıkken silinmiş ya da değişmişse yoktur.
	fn cizim_satiri(&self, c: &CizimPenceresi) -> Option<usize> {
		let (id, metin) = c.satir.as_ref()?;
		self.rows.iter().position(|satir| satir.id == *id && satir.text == *metin)
	}

	fn cizimi_yaz(&mut self, c: &CizimPenceresi) -> bool {
		let yaz = |carpan: f64| yol::cizim_yaz(&c.yol, carpan);
		let yer = self.cizim_satiri(c);
		if let Some((i, metin)) = yer.and_then(|i| Some((i, ass_tags::cizim_koy(&self.rows[i].text, yaz)?))) {
			return metin == self.rows[i].text || self.satirlari_duzenle(vec![i], "Çizim satıra yazıldı", |_, satir| satir.metin.clone_from(&metin));
		}
		let metin = ass_tags::cizim_koy("", yaz).unwrap_or_default();
		let temel = yer.or(self.secili).filter(|&i| i < self.rows.len());
		let satir = match temel {
			Some(i) => Satir { metin, oyuncu: String::new(), etki: String::new(), yorum: false, ..self.satir_al(i) },
			None => Satir { metin, ..self.varsayilan_satir() },
		};
		let yeni = temel.map_or(0, |i| i + 1);
		let oldu = self.apply_document_edit("Çizim yeni satır olarak eklendi", |h| satir_koy(h, yeni, &satir));
		if oldu { self.secim_yap(vec![yeni], yeni); }
		oldu
	}

	pub(super) fn cizim_penceresi(&mut self, ctx: &egui::Context) {
		let Some(mut c) = self.ek.cizim.take() else { return };
		if let Some(dosya) = c.arka_bekleyen.take() {
			c.bilgi = match c.arka_ac(ctx, &dosya) { Ok(()) => String::new(), Err(hata) => format!("Resim açılamadı: {hata}") };
		}
		if c.onizle && c.oniz.is_none() {
			match self.handle.ok_or_else(|| "Belge açık değil".to_owned()).and_then(Onizleme::ac) {
				Ok(oniz) => c.oniz = Some(oniz),
				Err(hata) => { c.onizle = false; c.bilgi = format!("Önizleme açılamadı: {hata}"); }
			}
		} else if !c.onizle {
			c.oniz = None;
		}
		let yeni_satir = self.cizim_satiri(&c).is_none_or(|i| ass_tags::cizim_koy(&self.rows[i].text, |_| String::new()).is_none());
		let baslik = if yeni_satir { "ASSDraw — yeni satır".to_owned() } else { format!("ASSDraw — satır {}", c.sira) };
		let kurucu = egui::ViewportBuilder::default().with_icon(crate::simge()).with_title(baslik).with_inner_size([980.0, 680.0]).with_min_inner_size([560.0, 420.0]);
		let video = self.video.is_some();
		let mut istek = Istek::Yok;
		ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("assdraw"), kurucu, |ui, _| {
			if ui.memory(|bellek| bellek.focused()).is_none() {
				let (geri, ileri) = ui.input_mut(|girdi| {
					let ileri = girdi.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z) || girdi.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
					(girdi.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), ileri)
				});
				if geri || ileri { c.geri(ileri); }
			}
			Panel::top("cizim-araclar").show(ui, |ui| c.arac_cubugu(ui));
			Panel::bottom("cizim-metin").show(ui, |ui| c.alt_panel(ui, yeni_satir, &mut istek));
			Panel::right("cizim-yan").exact_size(210.0).show(ui, |ui| {
				ScrollArea::vertical().show(ui, |ui| c.yan_panel(ui, video, &mut istek));
			});
			if let Some(Err(hata)) = c.oniz.as_mut().map(|oniz| oniz.ciz(ui.ctx(), &c.yol)) { c.bilgi = format!("Önizleme çizilemedi: {hata}"); }
			CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| c.alan(ui));
			if ui.input(|girdi| girdi.viewport().close_requested()) { c.kapatmayi_iste(&mut istek); }
		});
		match istek {
			Istek::Yok => {}
			Istek::Kapat => return,
			Istek::Yaz => {
				if self.cizimi_yaz(&c) { return; }
				c.bilgi.clone_from(&self.note);
			}
			Istek::ArkaVideo => {
				let betik = self.script_size().map_or((384.0, 288.0), |(gen, yuk)| (f64::from(gen), f64::from(yuk)));
				if let Some(video) = &self.video {
					match video_kare(video.handle, video.frame, video.w, video.hgt) {
						Ok(kare) => c.arka_koy(ctx, bgra_to_image(&kare, video.w, video.hgt), (0.0 - c.konum.0, 0.0 - c.konum.1), betik),
						Err(hata) => c.bilgi = format!("Video karesi alınamadı: {hata}"),
					}
				}
			}
			Istek::ArkaResim => {
				self.ek.cizim = Some(c);
				self.tarayici_ac(SecimTur::CizimArka);
				return;
			}
		}
		self.ek.cizim = Some(c);
	}

	pub(super) fn cizim_arka_sec(&mut self, dosya: &str) {
		if let Some(c) = self.ek.cizim.as_mut() { c.arka_bekleyen = Some(dosya.to_owned()); }
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn hazir_sekiller_cozulur() {
		for (ad, cizim) in HAZIR {
			let sekil = yol::cizim_coz(cizim, 1.0).unwrap_or_else(|| panic!("{ad}"));
			let (a, b) = yol::kutu(&sekil).unwrap();
			assert!(a.0 > -0.1 && a.1 > -0.1 && b.0 < 100.1 && b.1 < 100.1, "{ad}: {a:?} {b:?}");
		}
	}

	#[test]
	fn kitaplik_gidis_donus() {
		let sekiller = vec![("Ok işareti".to_owned(), "m 0 0 l 10 0 5 5".to_owned())];
		assert_eq!(kitaplik_coz(&kitaplik_yaz(&sekiller)), sekiller);
		assert_eq!(kitaplik_coz("bozuk\nad\tm 0\n\tm 0 0\nTamam\tm 0 0 l 1 1 2 0"), [("Tamam".to_owned(), "m 0 0 l 1 1 2 0".to_owned())]);
	}

	#[test]
	fn geri_alma_ve_metin() {
		let mut c = CizimPenceresi::yeni();
		c.sekil_ekle(HAZIR[0].1);
		c.sekil_ekle(HAZIR[0].1);
		// İkinci şekil birincinin sağına gelir.
		assert_eq!(yol::kutu(&c.yol), Some(((0.0, 0.0), (210.0, 100.0))));
		c.geri(false);
		assert_eq!(c.metin, HAZIR[0].1);
		c.geri(true);
		assert_eq!(c.yol.len(), 8);
		// Bozuk metin şekli silmez; bir yazma oturumu tek adımdır.
		c.metin = "m 0 0 l 5".into();
		c.metinden();
		assert!(c.metin_hata && c.yol.len() == 8);
		for metin in ["m 0 0 l 5 5", "m 0 0 l 5 5 9 0"] { c.metin = metin.into(); c.metinden(); }
		assert!(!c.metin_hata && c.yol.len() == 3);
		c.geri(false);
		assert_eq!(c.yol.len(), 8);
		c.geri(false);
		c.geri(false);
		assert!(!c.degisti() && c.gecmis.is_empty());
	}

	#[test]
	fn olcek_ve_donus() {
		assert_eq!(olcek_katlari((0.0, 0.0), (10.0, 10.0), (20.0, 5.0), (true, true), false), (2.0, 0.5));
		assert_eq!(olcek_katlari((0.0, 0.0), (10.0, 10.0), (20.0, 5.0), (true, true), true), (2.0, 2.0));
		assert_eq!(olcek_katlari((0.0, 0.0), (10.0, 5.0), (0.0, 50.0), (true, false), false), (0.01, 1.0));
		let p = dondur((10.0, 0.0), (0.0, 0.0), std::f64::consts::FRAC_PI_2);
		assert!(p.0.abs() < 1e-9 && (p.1 - 10.0).abs() < 1e-9);
	}
}
