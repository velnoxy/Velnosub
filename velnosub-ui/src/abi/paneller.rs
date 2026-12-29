//! Aegisub panellerinin düğmeleri: araç çubuğu, düzenleme kutusu, ses paneli,
//! karaoke şeridi ve videonun yanındaki görsel araçlar. Düğmeler komut
//! tablosundaki komutları çalıştırır; ipucu ve kısayol da oradan gelir.

use super::komutlar::{komut_bul, metin_kimligi, Komut};
use super::*;
use crate::islemler;
use egui::text::{CCursor, CCursorRange};

/// (ikon, komut); `None` ayraçtır.
type Oge = Option<(&'static str, &'static str)>;

const ARAC_CUBUGU: &[Oge] = &[
	Some((ikon::YENI, "subtitle/new")), Some((ikon::OPEN, "subtitle/open")), Some((ikon::SAVE, "subtitle/save")), None,
	Some((ikon::UNDO, "edit/undo")), Some((ikon::REDO, "edit/redo")), Some((ikon::SEARCH, "edit/find_replace")), None,
	Some((ikon::VIDEO, "video/open")), Some((ikon::AUDIO, "audio/open")), None,
	Some((ikon::GIT, "video/jump")), Some((ikon::YAKIN, "video/zoom/in")), Some((ikon::UZAK, "video/zoom/out")),
	Some((ikon::BASA, "video/jump/start")), Some((ikon::SONA, "video/jump/end")),
	Some((ikon::BASI_AL, "time/snap/start_video")), Some((ikon::SONU_AL, "time/snap/end_video")),
	Some((ikon::GORUNENLER, "subtitle/select/visible")), Some((ikon::SAHNE, "time/snap/scene")),
	Some((ikon::KAREYE, "time/frame/current")), Some((ikon::HIZALA, "time/align")), None,
	Some((ikon::PALETTE, "tool/style/manager")), Some((ikon::OZELLIK, "subtitle/properties")),
	Some((ikon::EK, "subtitle/attachment")), Some((ikon::FONT, "tool/font_collector")), None,
	Some((ikon::AUTOMATION, "am/manager")), None,
	Some((ikon::SAAT, "time/shift")), Some((ikon::STIL_ASISTANI, "tool/style/assistant")),
	Some((ikon::CEVIRI, "tool/translation_assistant")), Some((ikon::COZUNURLUK, "tool/resampleres")),
	Some((ikon::ZAMAN_DUZELT, "tool/time/postprocess")), Some((ikon::KANJI, "tool/time/kanji")),
	Some((ikon::YAZIM, "subtitle/spellcheck")), None,
	Some((ikon::SETTINGS, "app/options")), Some((ikon::GIZLE, "grid/tag/cycle_hiding")),
];

const SES_CUBUGU: &[Oge] = &[
	Some((ikon::SOL, "grid/line/prev")), Some((ikon::SAG, "grid/line/next")), None,
	Some((ikon::PLAY, "audio/play/selection")), Some((ikon::SATIR_CAL, "audio/play/line")),
	Some((ikon::STOP, "audio/stop")), None,
	Some((ikon::ONCE, "audio/play/selection/before")), Some((ikon::SONRA, "audio/play/selection/after")),
	Some((ikon::BASA, "audio/play/selection/begin")), Some((ikon::SONA, "audio/play/selection/end")),
	Some((ikon::SONA_KADAR, "audio/play/to_end")), None,
	Some((ikon::PAY_ON, "time/lead/in")), Some((ikon::PAY_SON, "time/lead/out")), None,
	Some((ikon::ONAY, "audio/commit")), Some((ikon::GIT, "audio/go_to")), None,
	Some((ikon::OTO_ISLE, "audio/opt/autocommit")), Some((ikon::OTO_SONRAKI, "audio/opt/autonext")),
	Some((ikon::OTO_KAYDIR, "audio/opt/autoscroll")), Some((ikon::SPEKTRUM, "audio/opt/spectrum")), None,
	Some((ikon::KARAOKE, "audio/karaoke")),
];

const GORSEL_ARACLAR: &[(&str, &str)] = &[
	(ikon::ARTI, "video/tool/cross"), (ikon::TASI, "video/tool/drag"), (ikon::DONDUR_Z, "video/tool/rotate/z"),
	(ikon::DONDUR_XY, "video/tool/rotate/xy"), (ikon::PERSPEKTIF, "video/tool/perspective"), (ikon::OLCEK, "video/tool/scale"),
	(ikon::KIRP, "video/tool/clip"), (ikon::VEKTOR, "video/tool/vector_clip"),
];

/// Metin kutusunun hemen üstündeki biçim düğmeleri.
const BICIMLER: &[(&str, &str)] = &[
	(ikon::BOLD, "edit/style/bold"), (ikon::ITALIC, "edit/style/italic"), (ikon::UNDERLINE, "edit/style/underline"),
	(ikon::STRIKE, "edit/style/strikeout"), (ikon::FONT, "edit/font"),
];

const RENKLER: [&str; 4] = ["edit/color/primary", "edit/color/secondary", "edit/color/outline", "edit/color/shadow"];

pub(super) const VIDEO_SAG_TIK: &[Option<&str>] = &[
	Some("video/frame/save"), Some("video/frame/copy"), None, Some("video/frame/save/raw"), Some("video/frame/copy/raw"), None,
	Some("video/frame/save/subs"), Some("video/frame/copy/subs"), None, Some("video/copy_coordinates"), Some("video/pan_reset"),
];

const ETIKETLER: [(&str, &str); 10] = [
	("Satır sonu (\\N)", "\\N"), ("\\an7  sol üst", "{\\an7}"), ("\\an8  üst", "{\\an8}"), ("\\an9  sağ üst", "{\\an9}"),
	("\\an4  sol orta", "{\\an4}"), ("\\an5  orta", "{\\an5}"), ("\\an6  sağ orta", "{\\an6}"),
	("\\an1  sol alt", "{\\an1}"), ("\\an2  alt", "{\\an2}"), ("\\an3  sağ alt", "{\\an3}"),
];

/// Hazır seçeneği de olan metin alanı (Aegisub'ın Oyuncu ve Efekt kutuları).
pub(super) fn secenekli_alan(
	ui: &mut egui::Ui, deger: &mut String, ipucu: &str, genislik: f32, secenekler: impl FnOnce() -> Vec<String>,
) -> bool {
	let mut degisti = cerceveli_alan(ui, TextEdit::singleline(deger).hint_text(ipucu).desired_width((genislik - 34.0).max(40.0)))
		.on_hover_text(ipucu).changed();
	ui.spacing_mut().button_padding.x = 1.0;
	ui.menu_button(ikon::ACILIR, |ui| {
		let secenekler = secenekler();
		if secenekler.is_empty() { ui.label(RichText::new("Dosyada henüz yok").weak()); }
		ScrollArea::vertical().max_height(260.0).show(ui, |ui| for ad in secenekler {
			if ui.selectable_label(*deger == ad, &ad).clicked() {
				*deger = ad;
				degisti = true;
				ui.close();
			}
		});
	}).response.on_hover_text(format!("{ipucu}: dosyada kullanılanlar"));
	degisti
}

/// Sıralı, tekrarsız, boşsuz.
pub(super) fn tekil<'a>(degerler: impl Iterator<Item = &'a String>) -> Vec<String> {
	degerler.filter(|deger| !deger.trim().is_empty()).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

pub(super) enum MetinIsi { Yok, Degisti, Komut(&'static str) }

/// Metnin üstünde duran, fareyi tutmayan küçük kutu; `vurgu` kalın yazılır.
fn ipucu_kutusu(ui: &egui::Ui, yer: egui::Pos2, metin: &str, vurgu: std::ops::Range<usize>) {
	egui::Area::new(egui::Id::unique("etiket-ipucu")).order(egui::Order::Tooltip).fixed_pos(yer).interactable(false).show(ui.ctx(), |ui| {
		egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(6, 3)).show(ui, |ui| {
			let (soluk, belirgin) = (ui.visuals().weak_text_color(), ui.visuals().strong_text_color());
			let font = egui::TextStyle::Body.resolve(ui.style());
			let mut is = egui::text::LayoutJob::default();
			for (parca, renk) in [(&metin[..vurgu.start], soluk), (&metin[vurgu.clone()], belirgin), (&metin[vurgu.end..], soluk)] {
				is.append(parca, 0.0, egui::TextFormat::simple(font.clone(), renk));
			}
			ui.label(is);
		});
	});
}

pub(super) fn ayar_yaz(ad: &str, deger: i64) { let _ = ayarlar::yaz(ad, &deger.to_string()); }

/// Aegisub'ın kaydırıcı eğrisi: 50 = olduğu gibi, küpü alınır.
fn egri(deger: i64) -> f32 { (deger as f32 / 50.0).powi(3) }

/// Dikey yakınlaştırmayı, bağlıysa ses düzeyini de değiştirir.
pub(super) fn dikey_yakinligi_yaz(deger: i64) {
	let deger = deger.clamp(1, 100);
	ayar_yaz("Audio/Zoom/Vertical", deger);
	if ayarlar::acik("Audio/Link") {
		ayar_yaz("Audio/Volume", deger.min(50));
		#[cfg(windows)]
		ses_duzeyi(deger.min(50));
	}
}

/// Dalga ve spektrumun dikey büyütmesi.
pub(super) fn dikey_oran() -> f32 { egri(ayarlar::sayi("Audio/Zoom/Vertical")).max(0.001) }

/// Uygulamanın ses düzeyi. `waveOut`, düzeyi yalnız bu sürecin oturumunda değiştirir.
#[cfg(windows)]
fn ses_duzeyi(deger: i64) {
	#[link(name = "winmm")]
	extern "system" { fn waveOutSetVolume(aygit: *mut std::ffi::c_void, duzey: u32) -> u32; }
	let duzey = (egri(deger).clamp(0.0, 1.0) * 65535.0) as u32;
	unsafe { waveOutSetVolume(u32::MAX as usize as *mut _, duzey << 16 | duzey) };
}

/// İlk oynatmada kayıtlı düzeyi uygular; tam düzeyde Windows karıştırıcısına dokunmaz.
pub(super) fn ses_duzeyini_yukle() {
	#[cfg(windows)]
	{
		static BIR_KEZ: std::sync::Once = std::sync::Once::new();
		let deger = ayarlar::sayi("Audio/Volume");
		BIR_KEZ.call_once(|| if deger < 50 { ses_duzeyi(deger); });
	}
}

impl GridApp {
	// ---- komut düğmeleri ----

	fn komut_dugmesi(&self, ui: &mut egui::Ui, simge: &str, kimlik: &str, boy: f32) -> Option<&'static Komut> {
		let komut = komut_bul(kimlik)?;
		let tus = self.kisayol_metni(ui.ctx(), komut);
		let etiket = komut.etiket.trim_end_matches('…');
		let ipucu = if tus.is_empty() { etiket.to_owned() } else { format!("{etiket} ({tus})") };
		let dugme = egui::Button::selectable(self.isaretli(kimlik) == Some(true), RichText::new(simge).size(boy * 0.7))
			.min_size(egui::vec2(boy, boy));
		let yanit = ui.add_enabled(self.kosul_uygun(komut.kosul), dugme).on_hover_text(&ipucu).on_disabled_hover_text(&ipucu);
		// Yalnız ikon taşıyan düğmenin ekran okuyucudaki adı.
		yanit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, yanit.enabled(), &ipucu));
		yanit.clicked().then_some(komut)
	}

	fn komut_dugmeleri(&mut self, ui: &mut egui::Ui, ogeler: &[Oge], boy: f32) {
		ui.spacing_mut().button_padding = egui::vec2(2.0, 1.0);
		ui.spacing_mut().item_spacing = egui::vec2(1.0, 1.0);
		let mut secilen = None;
		for oge in ogeler {
			match oge {
				Some((simge, kimlik)) => secilen = self.komut_dugmesi(ui, simge, kimlik, boy).or(secilen),
				None => { ui.separator(); }
			}
		}
		if let Some(komut) = secilen {
			let ctx = ui.ctx().clone();
			self.komut_calistir(komut, &ctx);
		}
	}

	pub(super) fn komutu_calistir(&mut self, kimlik: &str, ctx: &egui::Context) {
		if let Some(komut) = komut_bul(kimlik) { self.komut_calistir(komut, ctx); }
	}

	pub(super) fn arac_cubugu(&mut self, ui: &mut egui::Ui) {
		let boy = if cfg!(target_os = "android") { 32.0 } else { 26.0 };
		self.komut_dugmeleri(ui, ARAC_CUBUGU, boy);
	}

	// ---- düzenleme kutusu ----

	/// Biçim, yazı tipi, renk ve onay düğmeleri. Dönen komut, kutudaki
	/// değişiklikler yazıldıktan sonra çalıştırılmalıdır.
	pub(super) fn bicim_dugmeleri(&self, ui: &mut egui::Ui, satir: usize) -> Option<&'static str> {
		ui.spacing_mut().button_padding = egui::vec2(2.0, 1.0);
		ui.spacing_mut().item_spacing.x = 2.0;
		let konum = self.metin_secimi(ui.ctx()).map_or(0, |secim| secim.start);
		let mut secilen = None;
		for (simge, kimlik) in BICIMLER {
			if self.komut_dugmesi(ui, simge, kimlik, 24.0).is_some() { secilen = Some(*kimlik); }
		}
		for (sira, kimlik) in (1u8..).zip(RENKLER) {
			let Some(komut) = komut_bul(kimlik) else { continue };
			let tus = self.kisayol_metni(ui.ctx(), komut);
			let yanit = ui.add(egui::Button::new("").min_size(egui::vec2(24.0, 24.0)))
				.on_hover_text(format!("{} ({tus})", komut.etiket.trim_end_matches('…')));
			yanit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, komut.etiket));
			let kutu = yanit.rect.shrink(4.0);
			ui.painter().text(kutu.center_top(), egui::Align2::CENTER_TOP, sira, egui::FontId::proportional(11.0), ui.visuals().text_color());
			let serit = egui::Rect::from_min_max(egui::pos2(kutu.left(), kutu.bottom() - 5.0), kutu.max);
			ui.painter().rect(serit, 1.0, self.etkin_renk(satir, konum, sira).to_opaque(),
				egui::Stroke::new(1.0, ui.visuals().weak_text_color()), egui::StrokeKind::Outside);
			if yanit.clicked() { secilen = Some(kimlik); }
		}
		if self.komut_dugmesi(ui, ikon::ONAY, "grid/line/next/create", 24.0).is_some() { secilen = Some("grid/line/next/create"); }
		secilen
	}

	/// İmlece eklenecek hazır etiketler.
	pub(super) fn etiket_menusu(ui: &mut egui::Ui) -> Option<&'static str> {
		let mut secilen = None;
		ui.menu_button("Etiket", |ui| for (ad, etiket) in ETIKETLER {
			if ui.button(ad).clicked() { secilen = Some(etiket); ui.close(); }
		}).response.on_hover_text("İmlecin yerine satır sonu ya da hiza ekle");
		secilen
	}

	/// Metin kutusunun sağ tık menüsü: yazım önerileri, pano ve bölme.
	pub(super) fn metin_sag_tik(&mut self, yanit: &egui::Response, metin: &mut String, satir: usize) -> MetinIsi {
		let mut is = MetinIsi::Yok;
		yanit.context_menu(|ui| {
			let secim = self.metin_secimi(ui.ctx()).unwrap_or(0..0);
			let imlec = islemler::bayt_konumu(metin, secim.start);
			if let Some(sozluk) = self.dictionary.as_ref() {
				let yanlis = crate::spelling::words(metin).find(|aralik| aralik.start <= imlec && imlec <= aralik.end)
					.filter(|aralik| !sozluk.check(&metin[aralik.clone()]));
				if let Some(aralik) = yanlis {
					let sozcuk = metin[aralik.clone()].to_owned();
					// Öneri araması pahalıdır; menü açık kaldıkça yinelenmez.
					if self.ek.oneri.as_ref().is_none_or(|(eski, _)| *eski != sozcuk) {
						let mut oneriler = Vec::new();
						sozluk.suggest(&sozcuk, &mut oneriler);
						self.ek.oneri = Some((sozcuk.clone(), oneriler));
					}
					let oneriler = self.ek.oneri.as_ref().map_or(&[][..], |(_, oneriler)| oneriler);
					if oneriler.is_empty() { ui.add_enabled(false, egui::Button::new("Yazım önerisi yok")); }
					for oneri in oneriler.iter().take(7) {
						if ui.button(RichText::new(oneri).strong()).clicked() {
							metin.replace_range(aralik.clone(), oneri);
							is = MetinIsi::Degisti;
							ui.close();
						}
					}
					if ui.button(format!("“{sozcuk}” sözcüğünü sözlüğe ekle")).clicked() {
						self.sozluge_ekle(&sozcuk);
						ui.close();
					}
					ui.separator();
				}
			}
			self.esanlami_dene();
			if let Some(sozluk) = self.ek.esanlam.as_ref() {
				let aralik = crate::spelling::words(metin).find(|a| a.start <= imlec && imlec <= a.end);
				let anlamlar = aralik.as_ref().map(|a| sozluk.bul(&metin[a.clone()])).unwrap_or_default();
				let mut secilen = None;
				ui.add_enabled_ui(!anlamlar.is_empty(), |ui| ui.menu_button("Eşanlamlılar", |ui| {
					ScrollArea::vertical().max_height(320.0).show(ui, |ui| for (tur, sozcukler) in &anlamlar {
						ui.label(RichText::new(*tur).weak());
						for sozcuk in sozcukler { if ui.button(*sozcuk).clicked() { secilen = Some((*sozcuk).to_owned()); ui.close(); } }
					});
				}));
				if let (Some(aralik), Some(sozcuk)) = (aralik, secilen) {
					// "(ilişkili terim)" gibi açıklamalar metne girmez.
					metin.replace_range(aralik, sozcuk.split(" (").next().unwrap_or(&sozcuk));
					is = MetinIsi::Degisti;
				}
			} else if ui.button("Eşanlamlılar sözlüğü aç…").clicked() {
				self.tarayici_ac(SecimTur::EsAnlam);
				ui.close();
			}
			ui.separator();
			for (ad, komut) in [("Kes", egui::ViewportCommand::RequestCut), ("Kopyala", egui::ViewportCommand::RequestCopy)] {
				if ui.add_enabled(!secim.is_empty(), egui::Button::new(ad)).clicked() {
					ui.ctx().memory_mut(|bellek| bellek.request_focus(metin_kimligi(satir)));
					ui.ctx().send_viewport_cmd(komut);
					ui.close();
				}
			}
			if ui.button("Yapıştır").clicked() {
				ui.ctx().memory_mut(|bellek| bellek.request_focus(metin_kimligi(satir)));
				ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
				ui.close();
			}
			if ui.button("Tümünü seç").clicked() {
				let id = metin_kimligi(satir);
				if let Some(mut durum) = egui::TextEdit::load_state(ui.ctx(), id) {
					durum.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(metin.chars().count()))));
					durum.store(ui.ctx(), id);
				}
				ui.ctx().memory_mut(|bellek| bellek.request_focus(id));
				ui.close();
			}
			ui.separator();
			for kimlik in ["edit/line/split/preserve", "edit/line/split/estimate", "edit/line/split/video"] {
				let Some(komut) = komut_bul(kimlik) else { continue };
				if ui.add_enabled(self.kosul_uygun(komut.kosul), egui::Button::new(format!("Böl: {}", komut.etiket))).clicked() {
					is = MetinIsi::Komut(kimlik);
					ui.close();
				}
			}
		});
		is
	}

	/// Yazılan etiketin parametrelerini imlecin altında gösterir (`App/Call Tips`).
	pub(super) fn etiket_ipucu(ui: &egui::Ui, cikis: &egui::text_edit::TextEditOutput, metin: &str) {
		if !ayarlar::acik("App/Call Tips") || !cikis.response.has_focus() { return; }
		let Some(imlec) = cikis.cursor_range.map(|aralik| aralik.primary.index.0) else { return };
		let Some(ipucu) = islemler::etiket_ipucu(metin, islemler::bayt_konumu(metin, imlec)) else { return };
		let yer = cikis.galley.pos_from_cursor(CCursor::new(imlec)).left_bottom() + cikis.galley_pos.to_vec2();
		ipucu_kutusu(ui, yer + egui::vec2(0.0, 4.0), &ipucu.metin, ipucu.vurgu);
	}

	// ---- ses paneli ----

	pub(super) fn ses_paneli(&mut self, ui: &mut egui::Ui) {
		self.karaoke_tazele();
		let kirp = ui.clip_rect();
		let ust = ui.cursor().min;
		let genislik = ui.available_width().min(kirp.right() - ust.x).max(80.0);
		let serit = if self.ek.karaoke_acik { 34.0 } else { 0.0 };
		// Düğmeler dar panelde satır atlar; yükseklikleri bir önceki kareden bilinir.
		let bellek = ui.scope_id().with("ses-arac-yuk");
		let arac: f32 = ui.data(|veri| veri.get_temp(bellek)).unwrap_or(26.0);
		let dalga = (kirp.bottom() - ust.y - arac - serit - 6.0).max(44.0);
		const KAYDIRICI: f32 = 69.0;
		let kutu = |x: f32, y: f32, gen: f32, yuk: f32| egui::Rect::from_min_size(ust + egui::vec2(x, y), egui::vec2(gen, yuk));
		let cocuk = |ui: &mut egui::Ui, ad: &str, alan: egui::Rect| {
			let mut cocuk = ui.new_child(egui::UiBuilder::new().id_salt(ad).max_rect(alan));
			cocuk.set_clip_rect(alan.expand(1.0).intersect(kirp));
			cocuk
		};
		let mut alan = cocuk(ui, "ses-dalga", kutu(0.0, 0.0, genislik - KAYDIRICI, dalga));
		if let Some(mut ses) = self.audio.take() {
			self.ses_gostergesi(&mut alan, &mut ses);
			self.audio = Some(ses);
		}
		self.ses_kaydiricilari(&mut cocuk(ui, "ses-kaydirici", kutu(genislik - KAYDIRICI + 3.0, 0.0, KAYDIRICI - 3.0, dalga)), dalga);
		if self.ek.karaoke_acik {
			self.karaoke_seridi(&mut cocuk(ui, "ses-karaoke", kutu(0.0, dalga + 2.0, genislik, serit)));
		}
		let mut alan = cocuk(ui, "ses-arac", kutu(0.0, dalga + serit + 3.0, genislik, arac.max(26.0) + 60.0));
		let yeni = alan.horizontal_wrapped(|ui| {
			self.komut_dugmeleri(ui, SES_CUBUGU, 23.0);
			let zaman = self.audio.as_ref().map(|ses| &ses.zaman).filter(|zaman| zaman.degisti());
			if let Some((bas, son)) = zaman.and_then(|zaman| zaman.aralik()) {
				ui.label(RichText::new(format!(" {} – {} · işlenmedi", ms_ass(bas), ms_ass(son))).color(ui.visuals().warn_fg_color))
					.on_hover_text("Değişiklik, işleyince (G) satıra yazılır; işlemeden satır değiştirirsen bırakılır.");
			}
		}).response.rect.height();
		if (yeni - arac).abs() > 0.5 {
			ui.data_mut(|veri| veri.insert_temp(bellek, yeni));
			ui.ctx().request_repaint();
		}
		ui.allocate_rect(kutu(0.0, 0.0, genislik, dalga + serit + 3.0 + yeni), egui::Sense::hover());
	}

	/// Yatay yakınlaştırma, dikey yakınlaştırma, ses düzeyi ve son ikisini bağlayan düğme.
	fn ses_kaydiricilari(&mut self, ui: &mut egui::Ui, yukseklik: f32) {
		if self.audio.is_none() { return; }
		ui.spacing_mut().item_spacing = egui::vec2(1.0, 0.0);
		ui.spacing_mut().slider_width = (yukseklik - 22.0).max(20.0);
		ui.spacing_mut().interact_size = egui::vec2(20.0, 20.0);
		ui.spacing_mut().button_padding = egui::vec2(1.0, 0.0);
		let bagli = ayarlar::acik("Audio/Link");
		let (mut dikey, mut duzey) = (ayarlar::sayi("Audio/Zoom/Vertical"), ayarlar::sayi("Audio/Volume").min(50));
		let (eski_dikey, eski_duzey) = (dikey, duzey);
		let mut birakildi = false;
		ui.horizontal(|ui| {
			let eski = ayarlar::sayi("Audio/Zoom/Horizontal");
			let mut yatay = eski;
			let yanit = ui.add(egui::Slider::new(&mut yatay, -50..=30).vertical().show_value(false))
				.on_hover_text(format!("Yatay yakınlaştırma: saniyede {:.0} piksel (çift tık: %100)", crate::audio_timing::saniye_pikseli(eski)));
			if yanit.double_clicked() { yatay = 0; birakildi = true; }
			birakildi |= yanit.drag_stopped() || (yanit.changed() && !yanit.dragged());
			if yatay != eski { ayar_yaz("Audio/Zoom/Horizontal", yatay); }
			let yanit = ui.add(egui::Slider::new(&mut dikey, 0..=100).vertical().show_value(false))
				.on_hover_text(format!("Dikey yakınlaştırma: ×{:.1} (çift tık: ×1)", egri(dikey)));
			if yanit.double_clicked() { dikey = 50; birakildi = true; }
			birakildi |= yanit.drag_stopped() || (yanit.changed() && !yanit.dragged());
			let yanit = ui.add_enabled(cfg!(windows), egui::Slider::new(&mut duzey, 0..=50).vertical().show_value(false))
				.on_hover_text(format!("Ses düzeyi: %{:.0} (çift tık: %100)", egri(duzey) * 100.0));
			if yanit.double_clicked() { duzey = 50; birakildi = true; }
			birakildi |= yanit.drag_stopped() || (yanit.changed() && !yanit.dragged());
		});
		ui.horizontal(|ui| {
			for (simge, ad) in [(ikon::YATAY, "Yatay"), (ikon::DIKEY, "Dikey"), (ikon::DUZEY, "Ses")] {
				if simge == ikon::DIKEY {
					let simge = if bagli { ikon::BAGLI } else { ikon::BAGSIZ };
					let yanit = ui.add(egui::Button::selectable(bagli, RichText::new(simge).size(14.0)).min_size(egui::vec2(20.0, 20.0)))
						.on_hover_text("Dikey yakınlaştırma ile ses düzeyini birlikte değiştir");
					yanit.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, bagli, "Kaydırıcıları bağla"));
					if yanit.clicked() { let _ = ayarlar::cevir("Audio/Link"); }
					continue;
				}
				ui.add_sized([20.0, 20.0], egui::Label::new(RichText::new(simge).size(14.0).weak())).on_hover_text(ad);
			}
		});
		if bagli && dikey != eski_dikey { duzey = dikey.min(50); }
		else if bagli && duzey != eski_duzey { dikey = duzey; }
		if dikey != eski_dikey { ayar_yaz("Audio/Zoom/Vertical", dikey); }
		if duzey != eski_duzey {
			ayar_yaz("Audio/Volume", duzey);
			#[cfg(windows)]
			ses_duzeyi(duzey);
		}
		if birakildi { let _ = ayarlar::kaydet(); }
	}

	// ---- ses panelinde karaoke ----

	/// Ses paneli görünüyorsa şeridi açıp kapatır; yoksa ayrı pencereyi açar.
	pub(super) fn karaoke_ac(&mut self) {
		if self.ek.karaoke_acik { self.ek.karaoke_acik = false; return; }
		let panelde = self.ek.masaustu && self.audio.is_some() && matches!(self.ek.gorunum, Gorunum::Tam | Gorunum::SesAltyazi);
		if !panelde || self.belge_bicimi() == "srt" { self.open_karaoke_dialog(); return; }
		self.karaoke_dialog = None;
		self.ek.karaoke_acik = true;
	}

	fn karaoke_tazele(&mut self) {
		let satir = self.secili.and_then(|i| Some((i, self.rows.get(i)?)));
		let Some((i, satir)) = satir.filter(|_| self.ek.karaoke_acik) else { self.ek.karaoke = None; return };
		let anahtar = format!("{}\t{}\t{}\t{}\t{}", satir.id, self.current_revision, satir.bas, satir.son, satir.text);
		if self.ek.karaoke_anahtari == anahtar && self.ek.karaoke.is_some() { return; }
		let secili = self.ek.karaoke.as_ref().filter(|eski| eski.row == i).map_or(0, |eski| eski.selected);
		self.ek.karaoke = self.read_karaoke(i, secili).ok();
		self.ek.karaoke_anahtari = anahtar;
	}

	pub(super) fn karaoke_islem(&mut self, satir: usize, islem: i32, hece: usize, deger: i32) -> bool {
		self.apply_document_edit("Karaoke zamanlaması güncellendi", |taslak| {
			if unsafe { velnosub_abi_karaoke_edit(taslak, satir as c_int, islem, hece as c_int, deger) } == 0 { Ok(()) } else { Err(last_error()) }
		})
	}

	fn karaoke_seridi(&mut self, ui: &mut egui::Ui) {
		#[derive(Clone, Copy, PartialEq)]
		enum Hedef { Hece(usize), Bol(usize, usize), Birlestir(usize) }
		let Some(mut durum) = self.ek.karaoke.take() else {
			ui.label(RichText::new("Bu satırda heceye bölünecek metin yok").weak());
			return;
		};
		let (mut is, mut cal) = (None, false);
		ui.horizontal(|ui| {
			ui.spacing_mut().button_padding = egui::vec2(3.0, 1.0);
			if ui.button(ikon::CLOSE).on_hover_text("Karaoke kipinden çık").clicked() { self.ek.karaoke_acik = false; }
			cal = ui.button(ikon::PLAY).on_hover_text("Seçili heceyi oynat").clicked();
			if ui.add_enabled(durum.syllables.len() == 1, egui::Button::new("Sözcüklere böl")).clicked() { is = Some((0, 0, 0)); }
			ScrollArea::horizontal().id_salt("hece-seridi").show(ui, |ui| {
				let font = egui::TextStyle::Body.resolve(ui.style());
				let renk = ui.visuals().text_color();
				let yazilar: Vec<_> = durum.syllables.iter().map(|hece| ui.painter().layout_no_wrap(hece.text.clone(), font.clone(), renk)).collect();
				const BOSLUK: f32 = 6.0;
				let genislik: f32 = yazilar.iter().map(|yazi| yazi.size().x + 2.0 * BOSLUK).sum();
				let (alan, yanit) = ui.allocate_exact_size(egui::vec2(genislik.max(24.0), 24.0), egui::Sense::click());
				let fare = yanit.hover_pos();
				let mut hedef = None;
				let mut sol = alan.left();
				ui.painter().rect_filled(alan, 2.0, ui.visuals().extreme_bg_color);
				for (i, (hece, yazi)) in durum.syllables.iter().zip(&yazilar).enumerate() {
					let kutu = egui::Rect::from_min_size(egui::pos2(sol, alan.top()), egui::vec2(yazi.size().x + 2.0 * BOSLUK, alan.height()));
					let metin_sol = sol + BOSLUK;
					if i == durum.selected { ui.painter().rect_filled(kutu, 0.0, ui.visuals().selection.bg_fill.gamma_multiply(0.6)); }
					ui.painter().galley(egui::pos2(metin_sol, kutu.center().y - yazi.size().y * 0.5), yazi.clone(), renk);
					if i > 0 { ui.painter().vline(sol, alan.y_range(), egui::Stroke::new(1.5, ui.visuals().selection.stroke.color)); }
					if let Some(fare) = fare.filter(|fare| kutu.x_range().contains(fare.x)) {
						let ara = hece.text.char_indices().skip(1).enumerate()
							.map(|(sira, (bayt, _))| (bayt, metin_sol + yazi.pos_from_cursor(CCursor::new(sira + 1)).left()))
							.min_by(|a, b| (a.1 - fare.x).abs().total_cmp(&(b.1 - fare.x).abs())).filter(|(_, x)| (x - fare.x).abs() <= 3.0);
						hedef = Some(match ara {
							_ if i > 0 && fare.x - kutu.left() <= 4.0 => Hedef::Birlestir(i),
							_ if i + 1 < yazilar.len() && kutu.right() - fare.x <= 4.0 => Hedef::Birlestir(i + 1),
							Some((bayt, x)) => {
								ui.painter().vline(x, alan.y_range(), egui::Stroke::new(1.0, ui.visuals().warn_fg_color));
								Hedef::Bol(i, bayt)
							}
							None => Hedef::Hece(i),
						});
					}
					sol = kutu.right();
				}
				let yanit = match hedef {
					Some(Hedef::Hece(i)) => {
						let hece = &durum.syllables[i];
						yanit.on_hover_text(format!("{} ms — harflerin arasına tıkla: böl", hece.end - hece.start))
					}
					Some(Hedef::Bol(..)) => yanit.on_hover_text("Buradan böl"),
					Some(Hedef::Birlestir(_)) => yanit.on_hover_text("İki heceyi birleştir"),
					None => yanit,
				};
				if yanit.clicked() {
					match hedef {
						Some(Hedef::Hece(i)) => durum.selected = i,
						Some(Hedef::Bol(i, bayt)) => is = Some((1, i, bayt as i32)),
						Some(Hedef::Birlestir(i)) => is = Some((2, i, 0)),
						None => {}
					}
				}
			});
		});
		if cal {
			let hece = &durum.syllables[durum.selected];
			let (bas, son) = (i64::from(hece.start), i64::from(hece.end));
			if let Some(mut ses) = self.audio.take() {
				self.stop_timeline_playback();
				let (bas, son) = (ms_ornek(bas, ses.rate), ms_ornek(son, ses.rate));
				self.ses_oynat(&mut ses, bas, son - bas);
				self.audio = Some(ses);
			}
		}
		let satir = durum.row;
		self.ek.karaoke = Some(durum);
		if let Some((islem, hece, deger)) = is { self.karaoke_islem(satir, islem, hece, deger); }
	}

	/// Hece sınırları dalganın üstünde çizilir ve sürüklenerek kaydırılır.
	pub(super) fn karaoke_sinirlari(&mut self, ui: &egui::Ui, hiz: i32, dik: egui::Rect, g: &crate::audio_timing::Gorunum) {
		let Some(mut durum) = self.ek.karaoke.take() else { return };
		let renk = ui.visuals().warn_fg_color;
		let yer = |ms: i32| dik.left() + crate::audio_timing::ornek_to_px(ms_ornek(ms.into(), hiz), g);
		let gorunur = |ms: i32| (g.d0..=g.d0 + g.adet).contains(&ms_ornek(ms.into(), hiz));
		let mut is = None;
		for i in 1..durum.syllables.len() {
			let (bas, alt, ust) = (durum.syllables[i].start, durum.syllables[i - 1].start, durum.syllables[i].end);
			let tutulan = durum.drag_boundary && durum.selected == i;
			if !tutulan && !gorunur(bas) { continue; }
			let x = yer(if tutulan { durum.boundary } else { bas });
			let yanit = ui.interact(egui::Rect::from_x_y_ranges(x - 4.0..=x + 4.0, dik.y_range()),
				ui.scope_id().with(("hece-sinir", durum.row, i)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
			if yanit.drag_started() { (durum.selected, durum.boundary, durum.drag_boundary) = (i, bas, true); }
			if yanit.dragged() && durum.drag_boundary {
				if let Some(fare) = yanit.interact_pointer_pos() {
					let ms = ornek_ms(crate::audio_timing::px_to_ornek(fare.x - dik.left(), g), hiz) as i32;
					durum.boundary = ((ms + 5) / 10 * 10).clamp(alt, ust);
				}
			}
			if yanit.drag_stopped() && std::mem::take(&mut durum.drag_boundary) && durum.boundary != bas { is = Some((i, durum.boundary)); }
			ui.painter().vline(x, dik.y_range(), egui::Stroke::new(1.5, renk));
		}
		for (i, hece) in durum.syllables.iter().enumerate() {
			if !gorunur(hece.start) && !gorunur(hece.end) { continue; }
			let (bas, son) = (yer(hece.start), yer(hece.end));
			ui.painter().with_clip_rect(egui::Rect::from_x_y_ranges(bas..=son, dik.y_range()).intersect(ui.clip_rect()))
				.text(egui::pos2((bas + son) * 0.5, dik.top() + 18.0), egui::Align2::CENTER_TOP, hece.text.trim(),
					egui::FontId::proportional(13.0), if i == durum.selected { Color32::WHITE } else { renk });
		}
		let satir = durum.row;
		self.ek.karaoke = Some(durum);
		if let Some((hece, ms)) = is { self.karaoke_islem(satir, 3, hece, ms); }
	}

	// ---- video paneli ----

	/// Solda görsel araç sütunu, sağında videonun kendisi.
	pub(super) fn video_paneli(&mut self, ui: &mut egui::Ui) {
		let kirp = ui.clip_rect();
		let alan = egui::Rect::from_min_max(ui.cursor().min, egui::pos2(ui.max_rect().right().min(kirp.right()), kirp.bottom()));
		const SUTUN: f32 = 30.0;
		let sutun = egui::Rect::from_min_size(alan.min, egui::vec2(SUTUN, alan.height()));
		let mut cocuk = ui.new_child(egui::UiBuilder::new().id_salt("gorsel-araclar").max_rect(sutun));
		cocuk.set_clip_rect(sutun.intersect(kirp));
		ScrollArea::vertical().id_salt("gorsel-araclar").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
			.show(&mut cocuk, |ui| {
				ui.spacing_mut().button_padding = egui::vec2(2.0, 1.0);
				ui.spacing_mut().item_spacing.y = 2.0;
				for (simge, kimlik) in GORSEL_ARACLAR {
					if self.komut_dugmesi(ui, simge, kimlik, 26.0).is_some() { self.komutu_calistir(kimlik, &ui.ctx().clone()); }
				}
			});
		let video = egui::Rect::from_min_max(alan.min + egui::vec2(SUTUN + 2.0, 0.0), alan.max);
		let mut cocuk = ui.new_child(egui::UiBuilder::new().id_salt("video-govde").max_rect(video));
		cocuk.set_clip_rect(video.intersect(kirp));
		self.video_icerik(&mut cocuk, false, false);
		ui.allocate_rect(cocuk.min_rect().union(egui::Rect::from_min_size(alan.min, egui::vec2(alan.width(), 1.0))), egui::Sense::hover());
	}

	pub(super) fn video_sag_tik(&mut self, yanit: &egui::Response) {
		let mut secilen = None;
		yanit.context_menu(|ui| for oge in VIDEO_SAG_TIK {
			let Some(komut) = oge.and_then(komut_bul) else { ui.separator(); continue };
			let etiket = if komut.menu.ends_with("Kare görüntüsü") { format!("Kareyi {}", komut.etiket.to_lowercase()) } else { komut.etiket.into() };
			if ui.add_enabled(self.kosul_uygun(komut.kosul), egui::Button::new(etiket)
				.shortcut_text(self.kisayol_metni(ui.ctx(), komut))).clicked() {
				secilen = Some(komut);
				ui.close();
			}
		});
		if let Some(komut) = secilen { self.komut_calistir(komut, &yanit.ctx.clone()); }
	}
}
