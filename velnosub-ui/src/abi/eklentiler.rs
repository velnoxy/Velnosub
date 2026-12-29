//! `betik` modülündeki araçların penceresi: HYDRA, NecrosCopy, Relocator,
//! Shapery ve diğerleri. Formlar araçların kendi alan listesinden çizilir.

use super::komutlar::{satir_koy, satir_yaz};
use super::pencereler::pencere;
use super::*;
use crate::betik::{araclar, alfa_yaz, blok_coz, blok_yaz, renk_coz, renk_yaz, Alan, Arac, Baglam, Deger, Degerler, Etk, Resim, Sonuc, Stil, Zaman, KUMELER};
use crate::islemler::Satir;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};

/// Değerli etiket ızgarası: ad, açıklama, işaretlenince yazılan değer, sürükleme adımı.
const ETIKETLER: &[(&str, &str, &str, f64)] = &[
	("c", "Dolgu", "&HFFFFFF&", 0.0), ("2c", "İkincil", "&H0000FF&", 0.0), ("3c", "Kenarlık", "&H000000&", 0.0), ("4c", "Gölge", "&H000000&", 0.0),
	("alpha", "Saydamlık", "&H00&", 0.0), ("1a", "Dolgu saydamlığı", "&H00&", 0.0), ("3a", "Kenarlık saydamlığı", "&H00&", 0.0), ("4a", "Gölge saydamlığı", "&H00&", 0.0),
	("fs", "Yazı boyu", "50", 0.5), ("fscx", "Yatay ölçek", "100", 0.5), ("fscy", "Dikey ölçek", "100", 0.5), ("fsp", "Harf aralığı", "0", 0.1),
	("bord", "Kenarlık", "2", 0.1), ("shad", "Gölge", "2", 0.1), ("xshad", "Gölge X", "2", 0.1), ("yshad", "Gölge Y", "2", 0.1),
	("blur", "Bulanıklık", "1", 0.1), ("be", "Kenar yumuşatma", "1", 1.0), ("frz", "Dönüş Z", "0", 0.5), ("frx", "Dönüş X", "0", 0.5), ("fry", "Dönüş Y", "0", 0.5),
	("fax", "Eğim X", "0", 0.01), ("fay", "Eğim Y", "0", 0.01), ("b", "Kalın", "1", 1.0), ("i", "Eğik", "1", 1.0), ("an", "Hiza", "5", 1.0), ("q", "Satır kaydırma", "2", 1.0),
];

/// Yalnız adları seçilen etiketler.
const ADLAR: &[&str] = &["an", "pos", "move", "org", "clip", "iclip", "fad", "t", "fn", "fs", "fscx", "fscy", "fsp", "b", "i", "u", "s", "bord", "xbord", "ybord", "shad", "xshad", "yshad", "blur", "be",
	"c", "2c", "3c", "4c", "alpha", "1a", "2a", "3a", "4a", "frz", "frx", "fry", "fax", "fay", "k", "q", "r", "p"];

/// Arkada süren araç (AutoClip). Yalnız video okur; belgeye dokunmaz.
struct Is { sonuc: mpsc::Receiver<Sonuc>, iptal: Arc<AtomicBool>, okunan: Arc<AtomicUsize>, toplam: usize, satirlar: Vec<(usize, Satir)>, ad: &'static str }

#[derive(Default)]
pub(super) struct Eklentiler {
	acik: bool,
	kume: usize,
	/// Her kümede son açılan araç.
	secili: BTreeMap<usize, &'static str>,
	/// Araçların oturum boyunca hatırlanan son değerleri.
	degerler: BTreeMap<&'static str, Degerler>,
	son: Option<&'static str>,
	ara: String,
	bilgi: String,
	is: Option<Is>,
}

impl Drop for Is { fn drop(&mut self) { self.iptal.store(true, Ordering::Relaxed); } }

fn arac_bul(ad: &str) -> Option<&'static Arac> { araclar().find(|a| a.ad == ad) }

fn stil_cevir(s: &StyleRow) -> Stil {
	let say = |dizge: &str, i: usize, yoksa: f64| dizge.split(',').nth(i).and_then(|v| v.trim().parse().ok()).unwrap_or(yoksa);
	Stil {
		yazi: s.font.clone(), boyut: s.size,
		renkler: [&s.primary, &s.secondary, &s.outline, &s.shadow].map(|r| r.trim().to_string()),
		bicim: std::array::from_fn(|i| s.flags.split(',').nth(i).is_some_and(|b| matches!(b.trim(), "1" | "-1"))),
		hiza: s.alignment, kenarlar: std::array::from_fn(|i| say(&s.margins, i, 0.0) as i32),
		olcek: [say(&s.scale, 0, 100.0), say(&s.scale, 1, 100.0), say(&s.scale, 2, 0.0), say(&s.scale, 3, 0.0)],
		dis: say(&s.edge, 1, 0.0), golge: say(&s.edge, 2, 0.0),
	}
}

/// Boyanan yerin kutusu. Kenar pikselin saydamlığı konumu piksel altına indirir.
fn kutu(rgba: &[u8], gen: usize) -> Option<[f64; 4]> {
	let (mut sol, mut sag, mut ust, mut alt) = (usize::MAX, 0, None, 0);
	for (y, satir) in rgba.chunks_exact(gen * 4).enumerate() {
		// Boş satırlar sekizer baytlık adımlarla hızla geçilir.
		if satir.as_chunks::<8>().0.iter().all(|b| u64::from_ne_bytes(*b) == 0) && satir[satir.len() - 4..] == [0; 4] { continue; }
		let Some(ilk) = satir.as_chunks::<4>().0.iter().position(|p| p[3] > 0) else { continue };
		let son = satir.as_chunks::<4>().0.iter().rposition(|p| p[3] > 0).unwrap_or(ilk);
		sol = sol.min(ilk);
		sag = sag.max(son);
		ust.get_or_insert(y);
		alt = y;
	}
	let ust = ust?;
	let alfa = |x: usize, y: usize| f64::from(rgba[(y * gen + x) * 4 + 3]);
	let sutun = |x: usize| (ust..=alt).map(|y| alfa(x, y)).fold(0.0, f64::max) / 255.0;
	let sira = |y: usize| (sol..=sag).map(|x| alfa(x, y)).fold(0.0, f64::max) / 255.0;
	Some([sol as f64 + 1.0 - sutun(sol), ust as f64 + 1.0 - sira(ust), sag as f64 + sutun(sag), alt as f64 + sira(alt)])
}

/// Belgenin kopyasında açılan libass: seçili satırları başka metinle çizip ölçer.
struct Olcer { h: c_int, boyut: [usize; 2], tampon: RefCell<Vec<u8>>, bellek: RefCell<HashMap<(usize, String), Option<[f64; 4]>>> }

impl Drop for Olcer { fn drop(&mut self) { unsafe { velnosub_abi_render_close(self.h); velnosub_abi_close(self.h); } } }

impl Olcer {
	fn ac(belge: c_int, boyut: (i32, i32), satirlar: &[(usize, Satir)]) -> Result<Self, String> {
		let h = unsafe { velnosub_abi_snapshot(belge) };
		if h < 0 { return Err(last_error()); }
		let olcer = Olcer { h, boyut: [boyut.0 as usize, boyut.1 as usize], tampon: RefCell::new(vec![0; boyut.0 as usize * boyut.1 as usize * 4]), bellek: RefCell::default() };
		// Yorum satırı çizilmez; ölçmek için kopyada yorumdan çıkarılır.
		for (i, s) in satirlar.iter().filter(|(_, s)| s.yorum) { satir_yaz(h, *i, &Satir { yorum: false, ..s.clone() })?; }
		let font = CString::new(std::env::var("VELNOSUB_FONT").unwrap_or_else(|_| "./DejaVuSans.ttf".into())).map_err(|e| e.to_string())?;
		if unsafe { velnosub_abi_render_open(h, boyut.0, boyut.1, font.as_ptr(), c"Default".as_ptr()) } != 0 { return Err(last_error()); }
		Ok(olcer)
	}

	fn olc(&self, satir: usize, s: &Satir, metin: &str) -> Option<[f64; 4]> {
		*self.bellek.borrow_mut().entry((satir, metin.to_string())).or_insert_with(|| {
			let mut tampon = self.tampon.borrow_mut();
			let an = i32::try_from((s.bas + s.son) / 2).ok()?;
			satir_metin_cek(self.h, satir, metin, an, &mut tampon).ok()?;
			kutu(&tampon, self.boyut[0])
		})
	}
}

impl GridApp {
	pub(super) fn eklenti_ac(&mut self, kume: &str) {
		let e = &mut self.ek.eklenti;
		e.kume = KUMELER.iter().position(|k| *k == kume).unwrap_or(0);
		e.acik = true;
		e.ara.clear();
		e.bilgi.clear();
	}

	pub(super) fn eklenti_tekrarla(&mut self) {
		match self.ek.eklenti.son.and_then(arac_bul) {
			Some(arac) => self.eklenti_calistir(arac),
			None => self.note = "Henüz bir eklenti aracı kullanılmadı".into(),
		}
	}

	fn eklenti_bilgi(&mut self, bilgi: String) {
		self.ek.eklenti.bilgi = bilgi.clone();
		self.note = bilgi;
	}

	fn eklenti_calistir(&mut self, arac: &'static Arac) {
		if self.ek.eklenti.is.is_some() { return self.eklenti_bilgi("Önceki işlem sürüyor".into()); }
		let satirlar: Vec<(usize, Satir)> = self.selected_rows().into_iter().map(|i| (i, self.satir_al(i))).collect();
		let (Some(h), false) = (self.handle, satirlar.is_empty()) else { return self.eklenti_bilgi("Önce satır seç".into()) };
		let degerler = self.ek.eklenti.degerler.entry(arac.ad).or_insert_with(|| Degerler::varsayilan(arac.alanlar)).clone();
		self.ek.eklenti.son = Some(arac.ad);
		let boyut = self.script_size().unwrap_or((1280, 720));
		let stiller: BTreeMap<String, Stil> = self.stiller.iter().map(|s| (s.name.trim().to_string(), stil_cevir(s))).collect();
		let tohum = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |s| s.as_nanos() as u64);
		let girdi: Vec<Satir> = satirlar.iter().map(|s| s.1.clone()).collect();
		// Ölçer ilk gerektiğinde açılır; çoğu araç hiç çizmez.
		let olcer: RefCell<Option<Result<Olcer, String>>> = RefCell::new(None);
		let ciz = |sira: usize, metin: &str| {
			let mut olcer = olcer.borrow_mut();
			let (i, s) = satirlar.get(sira)?;
			olcer.get_or_insert_with(|| Olcer::ac(h, boyut, &satirlar)).as_ref().ok()?.olc(*i, s, metin)
		};
		let boyut_k = (f64::from(boyut.0), f64::from(boyut.1));

		if arac.kume == "AutoClip" {
			let Some(v) = &self.video else { return self.eklenti_bilgi("Bu araç için video açık olmalı".into()) };
			let kutular: Vec<_> = girdi.iter().enumerate().map(|(i, s)| ciz(i, &s.metin)).collect();
			let kareler = v.kare_cizelgesi();
			let (video, gen, yuk, simdi) = (v.handle, v.w, v.hgt, i64::from(v.kare_zamani(v.frame)));
			let toplam = girdi.iter().map(|s| (kareler.kare(s.son) - kareler.kare(s.bas)).max(0) as usize).sum::<usize>() + 1;
			let (gonder, sonuc) = mpsc::channel();
			let (iptal, okunan) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
			let (dur, sayac) = (iptal.clone(), okunan.clone());
			let is = std::thread::Builder::new().name("velnosub-autoclip".into()).spawn(move || {
				let resim = |kare: i64| {
					if dur.load(Ordering::Relaxed) { return Err("İptal edildi".to_string()); }
					sayac.fetch_add(1, Ordering::Relaxed);
					let bgra = video_kare(video, kare as c_int, gen, yuk)?;
					Ok(Resim { gen, yuk, rgb: bgra.as_chunks::<4>().0.iter().map(|p| [p[2], p[1], p[0]]).collect() })
				};
				let baglam = Baglam {
					stiller, boyut: boyut_k, ciz: &|i, _| kutular.get(i).copied().flatten(),
					zaman: Some(Zaman { kare: &|ms| kareler.kare(ms), ms: &|k| kareler.ms(k), simdi, adet: kareler.adet() }),
					resim: Some(&resim), tohum: Cell::new(tohum),
				};
				let _ = gonder.send((arac.calis)(&baglam, &girdi, &degerler));
			});
			if let Err(e) = is { return self.eklenti_bilgi(format!("{} başlatılamadı: {e}", arac.ad)); }
			self.ek.eklenti.acik = true;
			self.ek.eklenti.bilgi.clear();
			self.ek.eklenti.is = Some(Is { sonuc, iptal, okunan, toplam, satirlar, ad: arac.ad });
			return;
		}

		let sonuc = {
			let video = self.video.as_ref().map(|v| (v.kare_cizelgesi(), i64::from(v.kare_zamani(v.frame))));
			let kare = |ms| video.as_ref().map_or(0, |v| v.0.kare(ms));
			let ms = |k| video.as_ref().map_or(0, |v| v.0.ms(k));
			let baglam = Baglam {
				stiller, boyut: boyut_k, ciz: &ciz,
				zaman: video.as_ref().map(|v| Zaman { kare: &kare, ms: &ms, simdi: v.1, adet: v.0.adet() }),
				resim: None, tohum: Cell::new(tohum),
			};
			(arac.calis)(&baglam, &girdi, &degerler)
		};
		let acilis = olcer.into_inner().and_then(Result::err);
		match (sonuc, acilis) {
			(Ok(yeni), _) => self.eklenti_uygula(arac.ad, &satirlar, yeni),
			(Err(_), Some(hata)) => self.eklenti_bilgi(format!("{}: önizleme açılamadı: {hata}", arac.ad)),
			(Err(hata), None) => self.eklenti_bilgi(format!("{}: {hata}", arac.ad)),
		}
	}

	/// Sonucu tek geri alma adımı olarak yazar ve çıkan satırları seçer.
	fn eklenti_uygula(&mut self, ad: &str, eski: &[(usize, Satir)], yeni: Vec<Vec<Satir>>) {
		if eski.iter().zip(&yeni).all(|(e, y)| y.len() == 1 && y[0] == e.1) { return self.eklenti_bilgi(format!("{ad}: değişecek satır yok")); }
		let toplam: usize = yeni.iter().map(Vec::len).sum();
		if toplam > 100_000 { return self.eklenti_bilgi(format!("{ad}: {toplam} satır çıkıyor; seçimi küçült")); }
		let bosaldi = toplam == 0 && eski.len() == self.rows.len();
		let bos = self.varsayilan_satir();
		let tamam = self.apply_document_edit(ad, |h| {
			for ((i, e), parcalar) in eski.iter().zip(&yeni).rev() {
				let Some(ilk) = parcalar.first() else { satir_sil(h, *i)?; continue };
				if ilk != e { satir_yaz(h, *i, ilk)?; }
				for p in parcalar[1..].iter().rev() { satir_koy(h, i + 1, p)?; }
			}
			if bosaldi { satir_koy(h, 0, &bos)?; }
			Ok(())
		});
		if !tamam { self.ek.eklenti.bilgi = self.note.clone(); return; }
		let (mut secim, mut kayma) = (Vec::with_capacity(toplam), 0isize);
		for ((i, _), parcalar) in eski.iter().zip(&yeni) {
			let bas = i.wrapping_add_signed(kayma);
			secim.extend(bas..bas + parcalar.len());
			kayma += parcalar.len() as isize - 1;
		}
		let aktif = secim.first().copied().unwrap_or_else(|| eski[0].0.min(self.rows.len().saturating_sub(1)));
		if secim.is_empty() { secim.push(aktif); }
		self.secim_yap(secim, aktif);
		self.eklenti_bilgi(if toplam == eski.len() { format!("{ad}: {toplam} satır") } else { format!("{ad}: {} satırdan {toplam} satır", eski.len()) });
	}

	fn eklenti_isini_bitir(&mut self, ctx: &egui::Context) {
		let Some(is) = &self.ek.eklenti.is else { return };
		let sonuc = match is.sonuc.try_recv() {
			Ok(sonuc) => sonuc,
			Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(std::time::Duration::from_millis(100)); return; }
			Err(mpsc::TryRecvError::Disconnected) => Err("işlem beklenmedik biçimde durdu".into()),
		};
		let Some(mut is) = self.ek.eklenti.is.take() else { return };
		let satirlar = std::mem::take(&mut is.satirlar);
		match sonuc {
			Err(hata) => self.eklenti_bilgi(format!("{}: {hata}", is.ad)),
			// Bu arada düzenlenen satırların üzerine yazılmaz.
			Ok(_) if satirlar.iter().any(|(i, s)| *i >= self.rows.len() || self.satir_al(*i) != *s) =>
				self.eklenti_bilgi(format!("{}: satırlar bu arada değişti; yeniden uygula", is.ad)),
			Ok(yeni) => self.eklenti_uygula(is.ad, &satirlar, yeni),
		}
	}

	pub(super) fn eklenti_penceresi(&mut self, ctx: &egui::Context) {
		self.eklenti_isini_bitir(ctx);
		if !self.ek.eklenti.acik { return; }
		let secili_satir = self.selected_rows().len();
		let mut e = std::mem::take(&mut self.ek.eklenti);
		let (mut acik, mut calistir) = (true, None);
		let ekran = ctx.content_rect();
		let dar = ekran.width() < 700.0;
		pencere(ctx, "Eklentiler", &mut acik).default_width((ekran.width() - 40.0).min(720.0)).show(ctx, |ui| {
			ui.horizontal_wrapped(|ui| {
				for (i, kume) in KUMELER.iter().enumerate() {
					if ui.selectable_label(e.ara.is_empty() && e.kume == i, *kume).clicked() { e.kume = i; e.ara.clear(); e.bilgi.clear(); }
				}
			});
			ui.add(egui::TextEdit::singleline(&mut e.ara).hint_text("Bütün araçlarda ara").desired_width(f32::INFINITY));
			ui.separator();
			let terim = crate::islemler::ara_sade(e.ara.trim());
			let liste: Vec<&'static Arac> = araclar().filter(|a| if terim.is_empty() { a.kume == KUMELER[e.kume] } else {
				[a.ad, a.aciklama, a.kume].iter().any(|m| crate::islemler::ara_sade(m).contains(&terim))
			}).collect();
			// Aramada seçim aramaya özeldir; kümelerin son aracı değişmez.
			let anahtar = if terim.is_empty() { e.kume } else { KUMELER.len() };
			let mut secili = e.secili.get(&anahtar).copied().filter(|ad| liste.iter().any(|a| a.ad == *ad)).or(liste.first().map(|a| a.ad));
			let yuk = (ekran.height() * 0.5).clamp(160.0, 460.0);
			let liste_ciz = |ui: &mut egui::Ui, secili: &mut Option<&'static str>| for a in &liste {
				if ui.selectable_label(*secili == Some(a.ad), a.ad).on_hover_text(a.aciklama).clicked() { *secili = Some(a.ad); }
			};
			let mut form = |ui: &mut egui::Ui, secili: Option<&'static str>| {
				let Some(arac) = secili.and_then(arac_bul) else { ui.label("Eşleşen araç yok"); return };
				ui.strong(arac.ad);
				ui.label(arac.aciklama);
				let d = e.degerler.entry(arac.ad).or_insert_with(|| Degerler::varsayilan(arac.alanlar));
				egui::ScrollArea::vertical().id_salt(("eklenti-form", arac.ad)).max_height(yuk - 90.0).auto_shrink([false, true]).show(ui, |ui| {
					ui.push_id(arac.ad, |ui| for alan in arac.alanlar { alan_ciz(ui, alan, d); });
				});
				ui.add_space(6.0);
				ui.horizontal_wrapped(|ui| {
					let hazir = e.is.is_none() && secili_satir > 0;
					if ui.add_enabled(hazir, egui::Button::new("Uygula")).on_disabled_hover_text("Önce satır seç").clicked() { calistir = Some(arac); }
					if !arac.alanlar.is_empty() && ui.button("Varsayılana dön").clicked() { *d = Degerler::varsayilan(arac.alanlar); }
					ui.weak(format!("{secili_satir} satır seçili"));
				});
			};
			if dar {
				egui::ComboBox::from_id_salt("eklenti-arac").width(ui.available_width() - 8.0).selected_text(secili.unwrap_or("Araç seç")).show_ui(ui, |ui| liste_ciz(ui, &mut secili));
				form(ui, secili);
			} else {
				ui.horizontal_top(|ui| {
					ui.vertical(|ui| {
						ui.set_width(240.0);
						egui::ScrollArea::vertical().id_salt("eklenti-liste").max_height(yuk).auto_shrink([false, false]).show(ui, |ui| {
							ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| liste_ciz(ui, &mut secili));
						});
					});
					ui.separator();
					ui.vertical(|ui| form(ui, secili));
				});
			}
			if let Some(ad) = secili { e.secili.insert(anahtar, ad); }
			if let Some(is) = &e.is {
				ui.separator();
				let okunan = is.okunan.load(Ordering::Relaxed).min(is.toplam);
				ui.horizontal(|ui| {
					if ui.button("İptal").clicked() { is.iptal.store(true, Ordering::Relaxed); }
					ui.add(egui::ProgressBar::new(okunan as f32 / is.toplam.max(1) as f32).text(format!("{okunan} / {} kare", is.toplam)));
				});
			}
			if !e.bilgi.is_empty() { ui.separator(); ui.label(&e.bilgi); }
		});
		e.acik = acik;
		if !acik { e.is = None; }
		self.ek.eklenti = e;
		if let Some(arac) = calistir { self.eklenti_calistir(arac); }
	}
}

fn alan_ciz(ui: &mut egui::Ui, alan: &Alan, d: &mut Degerler) {
	let yazi = |d: &mut Degerler, ad: &'static str, yeni: String| { d.0.insert(ad, Deger::Yazi(yeni)); };
	match *alan {
		Alan::Sayi(ad, etiket, _) => {
			let mut v = d.s(ad);
			ui.horizontal(|ui| { if ui.add(egui::DragValue::new(&mut v).speed(0.1).max_decimals(3)).changed() { d.0.insert(ad, Deger::Sayi(v)); } ui.label(etiket); });
		}
		Alan::Acik(ad, etiket, _) => { let mut v = d.a(ad); if ui.checkbox(&mut v, etiket).changed() { d.0.insert(ad, Deger::Acik(v)); } }
		Alan::Sec(ad, etiket, secenekler) => {
			let mut v = d.n(ad).min(secenekler.len() - 1);
			ui.horizontal(|ui| {
				egui::ComboBox::from_id_salt(ad).selected_text(secenekler[v]).show_ui(ui, |ui| for (i, s) in secenekler.iter().enumerate() { ui.selectable_value(&mut v, i, *s); });
				ui.label(etiket);
			});
			d.0.insert(ad, Deger::Sayi(v as f64));
		}
		Alan::Yazi(ad, etiket, _) => {
			let mut v = d.y(ad).to_string();
			ui.horizontal(|ui| { if ui.add(egui::TextEdit::singleline(&mut v).desired_width(140.0)).changed() { yazi(d, ad, v); } ui.label(etiket); });
		}
		Alan::Uzun(ad, etiket) => {
			let mut v = d.y(ad).to_string();
			ui.label(etiket);
			egui::ScrollArea::vertical().id_salt(ad).max_height(120.0).show(ui, |ui| {
				if ui.add(egui::TextEdit::multiline(&mut v).desired_rows(5).desired_width(f32::INFINITY).code_editor()).changed() { yazi(d, ad, v); }
			});
		}
		Alan::Renk(ad, etiket, _) => {
			let mut v = d.y(ad).to_string();
			ui.horizontal(|ui| { if deger_ciz(ui, "c", &mut v, 0.0) { yazi(d, ad, v); } ui.label(etiket); });
		}
		Alan::Etiketler(ad) => {
			let mut blok = blok_coz(d.y(ad));
			let mut degisti = false;
			egui::Grid::new(ad).num_columns(if ui.available_width() > 420.0 { 4 } else { 2 }).show(ui, |ui| {
				let sutun = if ui.available_width() > 420.0 { 2 } else { 1 };
				for (n, &(etk, aciklama, ilk, hiz)) in ETIKETLER.iter().enumerate() {
					let yer = blok.iter().position(|e| e.mi(etk));
					let mut var = yer.is_some();
					if ui.checkbox(&mut var, format!("\\{etk}")).on_hover_text(aciklama).changed() {
						degisti = true;
						match yer { Some(i) => { blok.remove(i); } None => blok.push(Etk::yeni(etk, ilk)) }
					}
					match blok.iter_mut().find(|e| e.mi(etk)) {
						Some(e) => { ui.push_id(etk, |ui| degisti |= deger_ciz(ui, etk, &mut e.deger, hiz)); }
						None => { ui.weak(aciklama); }
					}
					if n % sutun == sutun - 1 { ui.end_row(); }
				}
			});
			let mut metin = if degisti { blok_yaz(&blok) } else { d.y(ad).to_string() };
			ui.label("Yazılacak etiketler (elle de düzenlenir)");
			if ui.add(egui::TextEdit::singleline(&mut metin).desired_width(f32::INFINITY).hint_text(r"\blur2\c&HFFFFFF&")).changed() || degisti { yazi(d, ad, metin); }
		}
		Alan::EtiketSec(ad, etiket, _) => {
			let mut secili: Vec<String> = d.adlar(ad).into_iter().map(String::from).collect();
			ui.label(etiket);
			let mut degisti = false;
			ui.horizontal_wrapped(|ui| {
				for etk in ADLAR {
					let mut var = secili.iter().any(|s| s == etk);
					if ui.toggle_value(&mut var, format!("\\{etk}")).changed() {
						degisti = true;
						if var { secili.push(etk.to_string()); } else { secili.retain(|s| s != etk); }
					}
				}
			});
			if degisti { yazi(d, ad, secili.join(" ")); }
		}
	}
}

fn deger_ciz(ui: &mut egui::Ui, etk: &str, deger: &mut String, hiz: f64) -> bool {
	if etk.ends_with('c') {
		let mut renk = renk_coz(deger).unwrap_or([255.0; 3]).map(|v| v as u8);
		let degisti = ui.color_edit_button_srgb(&mut renk).changed();
		if degisti { *deger = renk_yaz(renk.map(f64::from)); }
		return degisti;
	}
	if etk == "alpha" || (etk.len() == 2 && etk.ends_with('a')) {
		let mut v = renk_coz(deger).map_or(0.0, |r| r[0]) as u8;
		let degisti = ui.add(egui::DragValue::new(&mut v).suffix(" / 255")).on_hover_text("0 görünür, 255 görünmez").changed();
		if degisti { *deger = alfa_yaz(f64::from(v)); }
		return degisti;
	}
	let mut v: f64 = deger.trim().parse().unwrap_or(0.0);
	let degisti = ui.add(egui::DragValue::new(&mut v).speed(hiz.max(0.01)).max_decimals(3)).changed();
	if degisti { *deger = format!("{}", (v * 1000.0).round() / 1000.0); }
	degisti
}

#[cfg(test)]
mod testler {
	use super::*;
	use std::time::Duration;

	fn uygulama(satirlar: &[&str]) -> GridApp {
		let yol = std::env::temp_dir().join(format!("velnosub-eklenti-{}-{}.ass", std::process::id(), satirlar.len()));
		let olaylar: String = satirlar.iter().map(|s| format!("Dialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,{s}\n")).collect();
		std::fs::write(&yol, format!("[Script Info]\nScriptType: v4.00+\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,DejaVu Sans,60,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{olaylar}")).unwrap();
		std::env::set_var("VELNOSUB_FONT", test_koku().join("tools/cross/apk-ui/seed/DejaVuSans.ttf"));
		let mut app = GridApp::new(None, None);
		app.belge_ac(yol.to_str().unwrap()).unwrap();
		app.yerles();
		let _ = std::fs::remove_file(yol);
		app
	}

	/// Bütün satırlar birlikte çizilir.
	fn resim(app: &GridApp) -> Vec<u8> {
		let h = app.handle.unwrap();
		let font = CString::new(std::env::var("VELNOSUB_FONT").unwrap()).unwrap();
		let mut tampon = vec![0; 1280 * 720 * 4];
		unsafe {
			assert_eq!(velnosub_abi_render_open(h, 1280, 720, font.as_ptr(), c"Default".as_ptr()), 0, "{}", last_error());
			assert!(velnosub_abi_render_frame(h, 1000, tampon.as_mut_ptr(), tampon.len() as c_int) >= 0, "{}", last_error());
			velnosub_abi_render_close(h);
		}
		tampon
	}

	#[test]
	fn harflere_bolunen_yazi_ekranda_ayni_kalir() {
		let _sira = belge_sirasi();
		for metin in ["Merhaba dünya", r"{\an5\pos(640,360)\frz30}Döner\Niki satır", r"{\an7\pos(100,100)\fs40}bü{\fs90\b1}yük {\fscx150}geniş", r"{\an9\pos(1200,50)\fsp5}Aralıklı"] {
			let mut app = uygulama(&[metin]);
			let once = resim(&app);
			app.secim_yap(vec![0], 0);
			let bas = std::time::Instant::now();
			app.eklenti_calistir(arac_bul("Harflere böl").unwrap());
			println!("BOL {} satır, {} ms: {}", app.rows.len(), bas.elapsed().as_millis(), app.note);
			assert!(app.rows.len() > 5, "{}", app.note);
			assert_eq!(app.selected_rows().len(), app.rows.len());
			let sonra = resim(&app);
			let (a, b) = (kutu(&once, 1280).unwrap(), kutu(&sonra, 1280).unwrap());
			for i in 0..4 { assert!((a[i] - b[i]).abs() < 1.0, "{metin}: {a:?} {b:?}"); }
			// Kerning dahil, toplam fark yazının küçük bir payını geçmemeli.
			let alfa = |r: &[u8]| -> Vec<i32> { r.as_chunks::<4>().0.iter().map(|p| i32::from(p[3])).collect() };
			let (x, y) = (alfa(&once), alfa(&sonra));
			let fark: i64 = x.iter().zip(&y).map(|(a, b)| i64::from((a - b).abs())).sum();
			let hepsi: i64 = x.iter().map(|a| i64::from(*a)).sum();
			println!("FARK %{:.2}", fark as f64 * 100.0 / hepsi as f64);
			assert!(fark * 100 < hepsi * 8, "{metin}: %{:.1}", fark as f64 * 100.0 / hepsi as f64);
		}
	}

	#[test]
	fn sonuc_tek_adimda_yazilir_ve_secilir() {
		let _sira = belge_sirasi();
		let mut app = uygulama(&["bir", "iki üç", "dört"]);
		app.secim_yap(vec![1, 2], 1);
		app.eklenti_calistir(arac_bul("Kelimelere böl").unwrap());
		assert_eq!((app.rows.len(), app.selected_rows()), (4, vec![1, 2, 3]), "{}", app.note);
		app.geri_al();
		assert_eq!(app.rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["bir", "iki üç", "dört"]);
		// Video isteyen araç açık bir hata verir, belgeye dokunmaz.
		app.secim_yap(vec![0], 0);
		app.eklenti_calistir(arac_bul("Trambolin").unwrap());
		assert!(app.note.contains("video"), "{}", app.note);
		assert_eq!(app.rows.len(), 3);
	}

	#[test]
	fn pencere_butun_araclari_cizer() {
		let _sira = belge_sirasi();
		let mut app = uygulama(&["bir"]);
		let ctx = egui::Context::default();
		for gen in [400.0, 1200.0] { for arac in araclar() {
			app.eklenti_ac(arac.kume);
			let kume = app.ek.eklenti.kume;
			app.ek.eklenti.secili.insert(kume, arac.ad);
			let girdi = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(gen, 800.0))), ..Default::default() };
			let mut cikti = ctx.run_ui(girdi, |ui| app.eklenti_penceresi(ui.ctx()));
			cikti.textures_delta.clear();
			assert_eq!(app.ek.eklenti.secili[&kume], arac.ad);
			assert!(app.ek.eklenti.degerler.contains_key(arac.ad), "{}", arac.ad);
		} }
	}

	#[test]
	fn sekil_araclari_cizimi_yerinde_tutar() {
		let _sira = belge_sirasi();
		for metin in [r"{\an5\pos(640,360)\frz30\p1}m 0 0 l 200 0 200 80 0 80", r"{\an2\pos(300,300)\fscx150\p2}m 40 20 l 200 20 b 260 20 260 200 200 200 l 40 200", r"{\an9\pos(900,100)\org(800,200)\frz-40\p1}m -30 -10 l 100 0 100 60"] {
			for ad in ["Konumu ortaya al", "Konumu 0,0 yap", "Nokta sırasını ters çevir"] {
				let mut app = uygulama(&[metin]);
				let a = kutu(&resim(&app), 1280).unwrap();
				app.secim_yap(vec![0], 0);
				app.eklenti_calistir(arac_bul(ad).unwrap());
				assert_ne!(app.rows[0].text, metin, "{}", app.note);
				let b = kutu(&resim(&app), 1280).unwrap();
				for i in 0..4 { assert!((a[i] - b[i]).abs() < 1.0, "{ad} {metin}: {a:?} {b:?} {}", app.rows[0].text); }
			}
		}
	}

	/// Şekilden çıkan klip, aynı yerdeki şekli hiç kesmemeli.
	#[test]
	fn sekilden_klip_sekli_tam_kapatir() {
		let _sira = belge_sirasi();
		for metin in [r"{\an2\pos(300,300)\fscx150\p2}m 40 20 l 200 20 b 260 20 260 200 200 200 l 40 200", r"{\an9\pos(900,100)\p1}m -30 -10 l 100 0 100 60"] {
			let mut app = uygulama(&[metin]);
			let a = kutu(&resim(&app), 1280).unwrap();
			app.secim_yap(vec![0], 0);
			app.klip_islemi(crate::abi::betikler::KlipIslemi::Klibe);
			assert!(app.rows[0].text.contains("clip"), "{}", app.note);
			let b = kutu(&resim(&app), 1280).unwrap();
			for i in 0..4 { assert!((a[i] - b[i]).abs() < 1.0, "{metin}: {a:?} {b:?} {}", app.rows[0].text); }
		}
	}

	/// Satır oynatma her seferinde satırın ilk karesinden başlar, bitince oraya döner;
	/// boşluk da ardından yalnız satırı oynatır.
	#[test]
	fn satir_oynatma_basa_doner() {
		let _sira = belge_sirasi();
		let mut app = uygulama(&["bir", "iki"]);
		app.satirlari_duzenle(vec![0], "zaman", |_, s| { s.bas = 1000; s.son = 1400; });
		let ctx = egui::Context::default();
		app.video_ac("?dummy:23.976:200:64:36:20:40:60:c");
		let kare = |app: &mut GridApp, komut: Option<OynatKomutu>| {
			app.oynat_komutu = komut;
			let (oyn_bas, oyn_son, oyn_rate, oyn_toplam) = app.oynat_penceresi();
			let mut ist = VideoIstek { oyn_bas, oyn_son, oyn_rate, oyn_toplam, ..Default::default() };
			let mut cikti = ctx.run_ui(egui::RawInput::default(), |ui| { app.video_yukleme_sonucu(ui.ctx()); app.video_denetimleri(ui, false, false, true, &mut ist); });
			cikti.textures_delta.clear();
			std::thread::sleep(Duration::from_millis(5));
		};
		let sinir = std::time::Instant::now();
		while app.video.is_none() { assert!(sinir.elapsed().as_secs() < 20, "{}", app.note); kare(&mut app, None); }
		app.secim_yap(vec![0], 0);
		let v = |app: &GridApp| { let v = app.video.as_ref().unwrap(); (v.oynat, v.frame) };
		// Oynatır; bitene kadar görülen en büyük kareyi verir.
		let bitir = |app: &mut GridApp, komut| {
			kare(app, Some(komut));
			let (mut son, bas) = (v(app).1, std::time::Instant::now());
			while v(app).0 { assert!(bas.elapsed().as_secs() < 3, "satır sonunda durmadı"); kare(app, None); son = son.max(v(app).1); }
			son
		};
		app.video.as_mut().unwrap().frame = 150;
		// 1000 ms: 24. kare (1001 ms).
		for komut in [OynatKomutu::Satir, OynatKomutu::Satir, OynatKomutu::Tam, OynatKomutu::Tam] {
			let son = bitir(&mut app, komut);
			assert!((31..=34).contains(&son), "{son}");
			assert_eq!(v(&app), (false, 24));
		}
		// Ortada duraklatınca kaldığı yerden satır sonuna; oynarken yeniden istenince baştan.
		kare(&mut app, Some(OynatKomutu::Satir));
		while v(&app).1 < 28 { kare(&mut app, None); }
		kare(&mut app, Some(OynatKomutu::Duraklat));
		let durulan = v(&app);
		assert!(!durulan.0 && durulan.1 >= 28);
		kare(&mut app, Some(OynatKomutu::Tam));
		assert!(v(&app).0 && v(&app).1 >= durulan.1);
		kare(&mut app, Some(OynatKomutu::Satir));
		assert_eq!(v(&app).1, 24);
		bitir(&mut app, OynatKomutu::Satir);
		// Başka kareye gidilince boşluk yine videoyu oynatır.
		app.video.as_mut().unwrap().frame = 60;
		kare(&mut app, Some(OynatKomutu::Tam));
		assert!(app.video.as_ref().unwrap().satir_uzun > 5000);
	}

	/// Yüzde seçilince bölme videoyu tam sarar; büyüyünce de küçülünce de.
	#[test]
	fn arayuz_video_olcegine_uyar() {
		let _sira = belge_sirasi();
		let mut app = uygulama(&["bir", "iki"]);
		let ctx = egui::Context::default();
		app.video_ac("?dummy:23.976:200:1920:1080:20:40:60:c");
		let sinir = std::time::Instant::now();
		while app.video.is_none() {
			assert!(sinir.elapsed().as_secs() < 20, "{}", app.note);
			ctx.run_ui(egui::RawInput::default(), |ui| app.video_yukleme_sonucu(ui.ctx())).textures_delta.clear();
			std::thread::sleep(Duration::from_millis(5));
		}
		app.duzen = Duzen::Masaustu;
		// Görüntü, göründüğü kırpma alanı ve ızgaranın üst kenarı.
		let olc = |app: &mut GridApp, yuzde: Option<u16>| {
			app.video.as_mut().unwrap().olcek_yuzdesi = yuzde;
			let mut sonuc = None;
			for _ in 0..8 {
				let girdi = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1900.0, 1000.0))), ..Default::default() };
				let mut cikti = ctx.run_ui(girdi, |ui| app.masaustu_cerceve(ui, false));
				cikti.textures_delta.clear();
				let doku = app.video.as_ref().unwrap().dok.id();
				sonuc = cikti.shapes.iter().find_map(|s| match &s.shape {
					egui::Shape::Rect(r) if r.brush.as_ref().is_some_and(|b| b.fill_texture_id == doku) => Some((r.rect, s.clip_rect)),
					egui::Shape::Mesh(m) if m.texture_id == doku => Some((m.calc_bounds(), s.clip_rect)),
					_ => None,
				});
			}
			(sonuc.expect("görüntü çizilmedi"), app.ek.video_yerlesim)
		};
		let ((sigdir, _), _) = olc(&mut app, None);
		let mut yukler = Vec::new();
		for yuzde in [25, 50, 57, 50, 25] {
			let ((kare, kirpma), yer) = olc(&mut app, Some(yuzde));
			println!("BOL %{yuzde} {kare:?} {kirpma:?} {yer:?}");
			assert!((kare.width() - 19.2 * f32::from(yuzde)).abs() < 1.0);
			assert!(kirpma.expand(0.5).contains_rect(kare), "%{yuzde}: görüntü kırpılıyor {kare:?} {kirpma:?}");
			if yuzde >= 50 { assert!(kirpma.width() - kare.width() < 12.0, "%{yuzde}: bölme videodan geniş {kirpma:?}"); }
			yukler.push(yer.unwrap().1);
		}
		assert!(yukler[0] < yukler[1] && yukler[1] < yukler[2]);
		assert_eq!((yukler[1], yukler[0]), (yukler[3], yukler[4]));
		// Ekrana sığmayan ölçekte sağ yan ve ızgara kaybolmaz.
		let ((_, kirpma), _) = olc(&mut app, Some(200));
		assert!(kirpma.right() < 1540.0 && kirpma.bottom() < 900.0, "{kirpma:?}");
		// "Sığdır" önceki yerleşime döner.
		let ((yine, _), _) = olc(&mut app, None);
		assert!((yine.width() - sigdir.width()).abs() < 1.0, "{sigdir:?} {yine:?}");
	}

	#[test]
	fn videolu_araclar_gercek_karelerle_calisir() {
		let _sira = belge_sirasi();
		let mut app = uygulama(&[r"{\move(100,100,300,100)}bir"]);
		let ctx = egui::Context::default();
		app.video_ac("?dummy:23.976:100:640:360:20:40:60:c");
		let bas = std::time::Instant::now();
		while app.video.is_none() {
			assert!(bas.elapsed().as_secs() < 20, "{}", app.note);
			let mut cikti = ctx.run_ui(egui::RawInput::default(), |ui| app.video_yukleme_sonucu(ui.ctx()));
			cikti.textures_delta.clear();
			std::thread::sleep(Duration::from_millis(5));
		}
		app.secim_yap(vec![0], 0);
		app.eklenti_calistir(arac_bul("Önünden geçeni klip yap").unwrap());
		while app.ek.eklenti.is.is_some() {
			assert!(bas.elapsed().as_secs() < 40);
			app.eklenti_isini_bitir(&ctx);
			std::thread::sleep(Duration::from_millis(5));
		}
		// Tek renk videoda önünden geçen yok: klip çıkmaz, hareket kare kare korunur.
		assert!(app.rows.len() > 40 && app.rows.iter().all(|r| !r.text.contains("clip")), "{}", app.note);
		assert!(app.rows.windows(2).all(|c| c[0].son == c[1].bas));
		assert_eq!((app.rows[0].bas.as_str(), app.rows.last().unwrap().son.as_str()), ("0:00:00.00", "0:00:02.00"));
		app.geri_al();
		assert_eq!(app.rows.len(), 1);
	}
}
