//! Aegisub komut kümesi. `KOMUTLAR` tablosu menüleri, komut paletini ve
//! kısayol listesini birlikte besler; kimlikler Aegisub'ın komut adlarıdır.

use super::ayarlar;
use super::gorsel::VektorKip;
use super::pencereler::*;
use super::*;
use crate::hotkeys::Action;
use crate::islemler::{self, Birlestir, Satir, Sirala};
use egui::{Key, Modifiers};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kosul { Her, Satir, Video, Ses }

pub(crate) struct Komut {
	pub(crate) kimlik: &'static str,
	pub(crate) etiket: &'static str,
	/// `Menü` ya da `Menü|Alt menü`; boşsa yalnız palet ve kısayoldan erişilir.
	pub(super) menu: &'static str,
	pub(super) kosul: Kosul,
	pub(crate) tuslar: &'static [(Modifiers, Key)],
	/// Kısayolu `hotkeys::ACTIONS` içinde duran eski eylem.
	pub(crate) yerlesik: Option<Action>,
	pub(super) is: fn(&mut GridApp, &egui::Context),
}

type Is = fn(&mut GridApp, &egui::Context);
type Tuslar = &'static [(Modifiers, Key)];

const fn k(kimlik: &'static str, etiket: &'static str, menu: &'static str, kosul: Kosul, tuslar: Tuslar, is: Is) -> Komut {
	Komut { kimlik, etiket, menu, kosul, tuslar, yerlesik: None, is }
}

const fn y(eylem: Action, kimlik: &'static str, etiket: &'static str, menu: &'static str, kosul: Kosul, is: Is) -> Komut {
	Komut { kimlik, etiket, menu, kosul, tuslar: &[], yerlesik: Some(eylem), is }
}

use super::perspektif::PerspektifKip;
use super::betikler::{BetikPenceresi, KlipIslemi};
use Kosul::{Her, Satir as S, Ses, Video as V};
const YOK: Modifiers = Modifiers::NONE;
const CT: Modifiers = Modifiers::COMMAND;
const AL: Modifiers = Modifiers::ALT;
const SH: Modifiers = Modifiers::SHIFT;
const CS: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

pub(crate) const KOMUTLAR: &[Komut] = &[
	// Dosya
	y(Action::New, "subtitle/new", "Yeni altyazı", "Dosya", Her, |a, _| a.request_new_document()),
	y(Action::Open, "subtitle/open", "Altyazı aç…", "Dosya", Her, |a, _| a.tarayici_ac(SecimTur::Altyazi)),
	k("subtitle/open/video", "Videodan altyazı aç…", "Dosya", V, &[], |a, _| a.videodan_altyazi_ac()),
	k("subtitle/open/autosave", "Kurtarma kopyası aç…", "Dosya", Her, &[], |a, _| a.kurtarma_listesi()),
	k("subtitle/reload", "Yeniden aç", "Dosya", Her, &[], |a, _| a.yeniden_ac()),
	y(Action::Save, "subtitle/save", "Kaydet", "Dosya", Her, |a, _| a.kaydet()),
	y(Action::SaveAs, "subtitle/save/as", "Farklı kaydet…", "Dosya", Her, |a, _| a.kayit_yeri_sec()),
	k("tool/export", "Dışa aktar…", "Dosya", Her, &[], |a, _| a.disa_aktar_ac()),
	k("subtitle/properties", "Betik özellikleri…", "Dosya", Her, &[], |a, _| a.ozellikleri_ac()),
	k("subtitle/attachment", "Ekler…", "Dosya", Her, &[], |a, _| a.ek.ekler_acik = true),
	k("tool/font_collector", "Yazı tipi toplayıcı…", "Dosya", Her, &[], |a, _| a.open_font_collector()),
	k("subtitle/attachment/font", "Yazı tipi ekle…", "Dosya", Her, &[], |a, _| a.tarayici_ac(SecimTur::Font)),
	k("app/new_window", "Yeni pencere", "Dosya", Her, &[], |a, _| a.yeni_pencere()),
	k("app/exit", "Çıkış", "Dosya", Her, &[(CT, Key::Q)], |_, c| c.send_viewport_cmd(egui::ViewportCommand::Close)),
	// Düzenle
	y(Action::Undo, "edit/undo", "Geri al", "Düzenle", Her, |a, _| a.geri_al()),
	y(Action::Redo, "edit/redo", "İleri al", "Düzenle", Her, |a, _| a.ileri_al()),
	k("edit/line/cut", "Satırları kes (Ctrl+X)", "Düzenle", S, &[], |a, c| { a.satirlari_kopyala(c); a.satir_sil_tetik(); }),
	k("edit/line/copy", "Satırları kopyala (Ctrl+C)", "Düzenle", S, &[], |a, c| a.satirlari_kopyala(c)),
	k("edit/line/paste", "Satırları yapıştır (Ctrl+V)", "Düzenle", Her, &[], |a, c| a.pano_iste(c, Yapistir::Ekle)),
	k("edit/line/paste/over", "Üzerine yapıştır…", "Düzenle", S, &[(CS, Key::V)], |a, c| a.pano_iste(c, Yapistir::Uzerine)),
	y(Action::Find, "edit/find_replace", "Bul ve değiştir…", "Düzenle", Her, |a, _| a.ara_win = true),
	k("subtitle/find", "Bul…", "Düzenle", Her, &[(CT, Key::F)], |a, _| a.ara_win = true),
	k("subtitle/find/next", "Sonrakini bul", "Düzenle", Her, &[], |a, _| a.ara_ileri()),
	k("edit/clear", "Satır metnini temizle", "Düzenle", S, &[], |a, _| {
		a.secilileri_duzenle("Metin temizlendi", |_, s| s.metin.clear());
	}),
	k("edit/clear/text", "Etiketler kalsın, metni temizle", "Düzenle", S, &[], |a, _| {
		a.secilileri_duzenle("Metin temizlendi", |_, s| {
			s.metin = islemler::bolumler(&s.metin).into_iter().filter(|p| p.0).map(|(_, r)| &s.metin[r]).collect();
		});
	}),
	k("edit/revert", "Özgün metne dön", "Düzenle", S, &[], |a, _| a.ozgun_metni_yaz()),
	k("edit/insert_original", "Özgün metni imlece ekle", "Düzenle", S, &[], |a, c| a.ozgun_metni_ekle(c)),
	k("edit/style/bold", "Kalın", "Düzenle|Biçim", S, &[(CT, Key::B)], |a, c| a.bicim_cevir(c, "b", 0)),
	k("edit/style/italic", "İtalik", "Düzenle|Biçim", S, &[], |a, c| a.bicim_cevir(c, "i", 1)),
	k("edit/style/underline", "Altı çizili", "Düzenle|Biçim", S, &[(CT, Key::U)], |a, c| a.bicim_cevir(c, "u", 2)),
	k("edit/style/strikeout", "Üstü çizili", "Düzenle|Biçim", S, &[], |a, c| a.bicim_cevir(c, "s", 3)),
	k("edit/font", "Yazı tipi…", "Düzenle|Biçim", S, &[], |a, c| a.yazi_tipi_ac(c)),
	k("edit/color/primary", "Ana renk…", "Düzenle|Biçim", S, &[(AL, Key::Num1)], |a, c| a.renk_ac(c, 1)),
	k("edit/color/secondary", "İkincil renk…", "Düzenle|Biçim", S, &[(AL, Key::Num2)], |a, c| a.renk_ac(c, 2)),
	k("edit/color/outline", "Kontur rengi…", "Düzenle|Biçim", S, &[(AL, Key::Num3)], |a, c| a.renk_ac(c, 3)),
	k("edit/color/shadow", "Gölge rengi…", "Düzenle|Biçim", S, &[(AL, Key::Num4)], |a, c| a.renk_ac(c, 4)),
	// Altyazı
	k("subtitle/insert/before", "Önüne ekle", "Altyazı|Satır ekle", Her, &[], |a, _| a.satir_ekle_yerine(false, false)),
	k("subtitle/insert/after", "Sonrasına ekle", "Altyazı|Satır ekle", Her, &[], |a, _| a.satir_ekle_yerine(true, false)),
	k("subtitle/insert/before/videotime", "Önüne, video zamanında", "Altyazı|Satır ekle", V, &[], |a, _| a.satir_ekle_yerine(false, true)),
	k("subtitle/insert/after/videotime", "Sonrasına, video zamanında", "Altyazı|Satır ekle", V, &[], |a, _| a.satir_ekle_yerine(true, true)),
	y(Action::Duplicate, "edit/line/duplicate", "Satırları çoğalt", "Altyazı", S, |a, _| a.satir_ekle_tetik(true)),
	y(Action::Delete, "edit/line/delete", "Satırları sil", "Altyazı", S, |a, _| a.satir_sil_tetik()),
	k("edit/line/comment", "Yorum yap / kaldır", "Altyazı", S, &[], |a, _| a.toggle_selected_comments()),
	k("edit/line/join/concatenate", "Ard arda ekle", "Altyazı|Birleştir", S, &[], |a, _| a.satirlari_birlestir(Birlestir::Ardarda)),
	k("edit/line/join/keep_first", "İlkinin metnini tut", "Altyazı|Birleştir", S, &[], |a, _| a.satirlari_birlestir(Birlestir::IlkiniTut)),
	k("edit/line/join/as_karaoke", "Karaoke olarak", "Altyazı|Birleştir", S, &[], |a, _| a.satirlari_birlestir(Birlestir::Karaoke)),
	k("edit/line/recombine", "Bindirilmiş satırları ayır", "Altyazı|Birleştir", S, &[], |a, _| a.yeniden_birlestir()),
	k("edit/line/split/preserve", "İmleçten, aynı zamanla", "Altyazı|Böl", S, &[], |a, c| a.imlecten_bol(c, Bol::Ayni)),
	k("edit/line/split/estimate", "İmleçten, zamanı tahmin et", "Altyazı|Böl", S, &[], |a, c| a.imlecten_bol(c, Bol::Tahmin)),
	k("edit/line/split/video", "İmleçten, video karesinde", "Altyazı|Böl", V, &[], |a, c| a.imlecten_bol(c, Bol::Video)),
	k("edit/line/split/before", "Geçerli kareden önce", "Altyazı|Böl", V, &[(CT, Key::D)], |a, _| a.kareden_bol(true)),
	k("edit/line/split/after", "Geçerli kareden sonra", "Altyazı|Böl", V, &[(CS, Key::D)], |a, _| a.kareden_bol(false)),
	k("edit/line/split/by_karaoke", "Karaoke hecelerine", "Altyazı|Böl", S, &[], |a, _| a.hecelere_bol()),
	k("grid/sort/start", "Başlangıç", "Altyazı|Tümünü sırala", Her, &[], |a, _| a.sirala(Sirala::Baslangic, false)),
	k("grid/sort/end", "Bitiş", "Altyazı|Tümünü sırala", Her, &[], |a, _| a.sirala(Sirala::Bitis, false)),
	k("grid/sort/style", "Stil", "Altyazı|Tümünü sırala", Her, &[], |a, _| a.sirala(Sirala::Stil, false)),
	k("grid/sort/actor", "Oyuncu", "Altyazı|Tümünü sırala", Her, &[], |a, _| a.sirala(Sirala::Oyuncu, false)),
	k("grid/sort/effect", "Efekt", "Altyazı|Tümünü sırala", Her, &[], |a, _| a.sirala(Sirala::Etki, false)),
	k("grid/sort/layer", "Katman", "Altyazı|Tümünü sırala", Her, &[], |a, _| a.sirala(Sirala::Katman, false)),
	k("grid/sort/text", "Metin", "Altyazı|Tümünü sırala", Her, &[], |a, _| a.sirala(Sirala::Metin, false)),
	k("grid/sort/text_stripped", "Etiketsiz metin", "Altyazı|Tümünü sırala", Her, &[], |a, _| a.sirala(Sirala::YalinMetin, false)),
	k("grid/sort/start/selected", "Başlangıç (seçili)", "Altyazı|Seçilileri sırala", S, &[], |a, _| a.sirala(Sirala::Baslangic, true)),
	k("grid/sort/end/selected", "Bitiş (seçili)", "Altyazı|Seçilileri sırala", S, &[], |a, _| a.sirala(Sirala::Bitis, true)),
	k("grid/sort/style/selected", "Stil (seçili)", "Altyazı|Seçilileri sırala", S, &[], |a, _| a.sirala(Sirala::Stil, true)),
	k("grid/sort/actor/selected", "Oyuncu (seçili)", "Altyazı|Seçilileri sırala", S, &[], |a, _| a.sirala(Sirala::Oyuncu, true)),
	k("grid/sort/effect/selected", "Efekt (seçili)", "Altyazı|Seçilileri sırala", S, &[], |a, _| a.sirala(Sirala::Etki, true)),
	k("grid/sort/layer/selected", "Katman (seçili)", "Altyazı|Seçilileri sırala", S, &[], |a, _| a.sirala(Sirala::Katman, true)),
	k("grid/sort/text/selected", "Metin (seçili)", "Altyazı|Seçilileri sırala", S, &[], |a, _| a.sirala(Sirala::Metin, true)),
	k("grid/sort/text_stripped/selected", "Etiketsiz metin (seçili)", "Altyazı|Seçilileri sırala", S, &[], |a, _| a.sirala(Sirala::YalinMetin, true)),
	k("grid/swap", "İki satırı takas et", "Altyazı|Taşı", S, &[], |a, _| a.takas()),
	k("grid/move/up", "Yukarı taşı", "Altyazı|Taşı", S, &[(AL, Key::ArrowUp)], |a, _| a.satirlari_tasi(true)),
	k("grid/move/down", "Aşağı taşı", "Altyazı|Taşı", S, &[(AL, Key::ArrowDown)], |a, _| a.satirlari_tasi(false)),
	k("grid/fold/create", "Seçimden grup oluştur", "Altyazı|Gruplar", S, &[], |a, _| a.kat_olustur()),
	k("grid/fold/toggle", "Grubu aç / kapat", "Altyazı|Gruplar", S, &[], |a, _| a.kat_ayarla(false, None)),
	k("grid/fold/open", "Grubu aç", "Altyazı|Gruplar", S, &[], |a, _| a.kat_ayarla(false, Some(false))),
	k("grid/fold/close", "Grubu kapat", "Altyazı|Gruplar", S, &[], |a, _| a.kat_ayarla(false, Some(true))),
	k("grid/fold/clear", "Grubu kaldır", "Altyazı|Gruplar", S, &[], |a, _| a.kat_kaldir(false)),
	k("grid/fold/open_all", "Tüm grupları aç", "Altyazı|Gruplar", Her, &[], |a, _| a.kat_ayarla(true, Some(false))),
	k("grid/fold/close_all", "Tüm grupları kapat", "Altyazı|Gruplar", Her, &[], |a, _| a.kat_ayarla(true, Some(true))),
	k("grid/fold/clear_all", "Tüm grupları kaldır", "Altyazı|Gruplar", Her, &[], |a, _| a.kat_kaldir(true)),
	y(Action::SelectAll, "subtitle/select/all", "Tümünü seç", "Altyazı", Her, |a, _| {
		let hepsi = (0..a.rows.len()).collect();
		a.secim_yap(hepsi, a.secili.unwrap_or(0));
	}),
	k("subtitle/select/visible", "Videoda görünenleri seç", "Altyazı", V, &[], |a, _| a.gorunenleri_sec()),
	k("tool/line/select", "Satır seç…", "Altyazı", Her, &[], |a, _| a.ek.sec.acik = true),
	k("tool/style/manager", "Stil yöneticisi…", "Altyazı", Her, &[], |a, _| a.stil_win = true),
	k("tool/style/assistant", "Stil asistanı…", "Altyazı", S, &[], |a, _| a.stil_asistani_ac()),
	k("tool/translation_assistant", "Çeviri asistanı…", "Altyazı", S, &[], |a, _| a.open_translation()),
	k("tool/assdraw", "ASSDraw (vektör çizim)…", "Altyazı", Her, &[], |a, _| a.cizim_ac()),
	k("subtitle/spellcheck", "Yazım denetimi…", "Altyazı", Her, &[], |a, _| a.yazim_ac()),
	k("tool/resampleres", "Çözünürlüğü uyarla…", "Altyazı", Her, &[], |a, _| a.open_resample_dialog()),
	// Zamanlama
	y(Action::ShiftTimes, "time/shift", "Zamanları kaydır…", "Zamanlama", Her, |a, _| a.shift_win = true),
	k("tool/time/postprocess", "Zamanlamayı düzelt…", "Zamanlama", Her, &[], |a, _| a.open_timing_processor()),
	k("audio/karaoke", "Karaoke zamanlaması…", "Zamanlama", S, &[], |a, _| a.karaoke_ac()),
	k("tool/time/kanji", "Kanji zaman aktarımı…", "Zamanlama", Her, &[], |a, _| a.open_kanji_dialog()),
	k("time/align", "Videoya hizala…", "Zamanlama", V, &[], |a, _| a.hizala_ac()),
	k("time/snap/start_video", "Başlangıcı videoya getir", "Zamanlama|Video karesi", V, &[(CT, Key::Num3)], |a, _| a.videoya_getir(true)),
	k("time/snap/end_video", "Bitişi videoya getir", "Zamanlama|Video karesi", V, &[(CT, Key::Num4)], |a, _| a.videoya_getir(false)),
	k("time/snap/scene", "Sahneye oturt", "Zamanlama|Video karesi", V, &[(CT, Key::Num5)], |a, _| a.sahneye_oturt()),
	k("time/frame/current", "Seçimi geçerli kareye kaydır", "Zamanlama|Video karesi", V, &[(CT, Key::Num6)], |a, _| a.kareye_kaydir()),
	k("time/snap/start_frame", "Başlangıcı en yakın kareye oturt", "Zamanlama|Video karesi", V, &[], |a, _| a.kareye_oturt(true, false)),
	k("time/snap/end_frame", "Bitişi en yakın kareye oturt", "Zamanlama|Video karesi", V, &[], |a, _| a.kareye_oturt(false, true)),
	k("time/continuous/start", "Başlangıcı önceki bitişe", "Zamanlama|Kesintisiz yap", S, &[], |a, _| a.kesintisiz(true)),
	k("time/continuous/end", "Bitişi sonraki başlangıca", "Zamanlama|Kesintisiz yap", S, &[], |a, _| a.kesintisiz(false)),
	k("time/lead/both", "Öne ve sona pay", "Zamanlama|Pay ekle", S, &[], |a, _| a.pay_ekle(true, true)),
	k("time/lead/in", "Öne pay", "Zamanlama|Pay ekle", S, &[(YOK, Key::C)], |a, _| a.pay_ekle(true, false)),
	k("time/lead/out", "Sona pay", "Zamanlama|Pay ekle", S, &[(YOK, Key::V)], |a, _| a.pay_ekle(false, true)),
	k("time/start/increase", "Başlangıcı 10 ms ileri al", "Zamanlama|İnce ayar", S, &[], |a, _| a.ince_ayar(10, 0, false)),
	k("time/start/decrease", "Başlangıcı 10 ms geri al", "Zamanlama|İnce ayar", S, &[], |a, _| a.ince_ayar(-10, 0, false)),
	k("time/length/increase", "Süreyi 10 ms uzat", "Zamanlama|İnce ayar", S, &[(YOK, Key::Plus)], |a, _| a.ince_ayar(0, 10, false)),
	k("time/length/decrease", "Süreyi 10 ms kısalt", "Zamanlama|İnce ayar", S, &[(YOK, Key::Minus)], |a, _| a.ince_ayar(0, -10, false)),
	k("time/length/increase/shift", "Süreyi uzat, sonrakini kaydır", "Zamanlama|İnce ayar", S, &[(SH, Key::Plus)], |a, _| a.ince_ayar(0, 10, true)),
	k("time/length/decrease/shift", "Süreyi kısalt, sonrakini kaydır", "Zamanlama|İnce ayar", S, &[(SH, Key::Minus)], |a, _| a.ince_ayar(0, -10, true)),
	k("grid/line/prev", "Önceki satır", "Zamanlama", Her, &[(YOK, Key::ArrowUp), (YOK, Key::Z)], |a, _| a.satira_git(-1, false)),
	k("grid/line/next", "Sonraki satır", "Zamanlama", Her, &[(YOK, Key::ArrowDown), (YOK, Key::X)], |a, _| a.satira_git(1, false)),
	k("grid/line/next/create", "Sonraki satır, yoksa ekle", "Zamanlama", Her, &[], |a, _| a.satira_git(1, true)),
	// Video
	k("video/open", "Video aç…", "Video", Her, &[], |a, _| a.tarayici_ac(SecimTur::Video)),
	k("video/open/dummy", "Boş video…", "Video", Her, &[], |a, _| a.bos_video_ac()),
	k("video/close", "Videoyu kapat", "Video", V, &[], |a, _| a.video_kapat()),
	k("video/reload", "Videoyu yeniden yükle", "Video", V, &[], |a, _| {
		if let Some(yol) = a.video.as_ref().map(|v| v.yol.clone()) { a.video_ac(&yol); }
	}),
	k("video/details", "Video ayrıntıları", "Video", V, &[], |a, _| a.ek.ayrinti_acik = true),
	k("video/detach", "Videoyu ayrı pencereye al", "Video", V, &[], |a, _| a.ek.ayrik_video = !a.ek.ayrik_video),
	y(Action::PlayPause, "video/play", "Oynat / Duraklat", "Video", V, |a, _| a.oynat_duraklat()),
	k("video/play/toggle", "Videoyu oynat", "", V, &[(CT, Key::P)], |a, _| a.oynat_duraklat()),
	k("video/play/line", "Satırı oynat", "Video", V, &[], |a, _| a.oynat_komutu = Some(OynatKomutu::Satir)),
	k("video/stop", "Durdur", "Video", V, &[], |a, _| a.stop_timeline_playback()),
	k("grid/line/page_up", "Bir sayfa yukarı", "", Her, &[(YOK, Key::PageUp)], |a, _| a.satira_atla(-10, false)),
	k("grid/line/page_down", "Bir sayfa aşağı", "", Her, &[(YOK, Key::PageDown)], |a, _| a.satira_atla(10, false)),
	k("grid/line/first", "İlk satır", "", Her, &[(YOK, Key::Home)], |a, _| a.satira_atla(isize::MIN, false)),
	k("grid/line/last", "Son satır", "", Her, &[(YOK, Key::End)], |a, _| a.satira_atla(isize::MAX, false)),
	k("grid/select/up", "Seçimi yukarı genişlet", "", S, &[(SH, Key::ArrowUp)], |a, _| a.satira_atla(-1, true)),
	k("grid/select/down", "Seçimi aşağı genişlet", "", S, &[(SH, Key::ArrowDown)], |a, _| a.satira_atla(1, true)),
	k("grid/select/first", "Seçimi başa kadar genişlet", "", S, &[(SH, Key::Home)], |a, _| a.satira_atla(isize::MIN, true)),
	k("grid/select/last", "Seçimi sona kadar genişlet", "", S, &[(SH, Key::End)], |a, _| a.satira_atla(isize::MAX, true)),
	k("video/frame/next", "Sonraki kare", "Video|Git", V, &[(YOK, Key::ArrowRight)], |a, c| a.kare_adimla(c, 1)),
	k("video/frame/prev", "Önceki kare", "Video|Git", V, &[(YOK, Key::ArrowLeft)], |a, c| a.kare_adimla(c, -1)),
	k("video/frame/next/keyframe", "Sonraki ana kare", "Video|Git", V, &[(SH, Key::ArrowRight)], |a, c| a.ana_kareye_git(c, true)),
	k("video/frame/prev/keyframe", "Önceki ana kare", "Video|Git", V, &[(SH, Key::ArrowLeft)], |a, c| a.ana_kareye_git(c, false)),
	k("video/frame/next/boundary", "Sonraki satır sınırı", "Video|Git", V, &[(CT, Key::ArrowRight)], |a, c| a.sinira_git(c, true)),
	k("video/frame/prev/boundary", "Önceki satır sınırı", "Video|Git", V, &[(CT, Key::ArrowLeft)], |a, c| a.sinira_git(c, false)),
	k("video/frame/next/large", "Büyük adım ileri", "Video|Git", V, &[(AL, Key::ArrowRight)], |a, c| {
		a.kare_adimla(c, ayarlar::sayi("Video/Slider/Fast Jump Step") as i32);
	}),
	k("video/frame/prev/large", "Büyük adım geri", "Video|Git", V, &[(AL, Key::ArrowLeft)], |a, c| {
		a.kare_adimla(c, -(ayarlar::sayi("Video/Slider/Fast Jump Step") as i32));
	}),
	k("video/jump", "Kareye veya zamana git…", "Video|Git", V, &[(CT, Key::G)], |a, _| a.git_ac()),
	k("video/jump/start", "Satırın başına git", "Video|Git", V, &[(CT, Key::Num1)], |a, c| a.satir_ucuna_git(c, true)),
	k("video/jump/end", "Satırın sonuna git", "Video|Git", V, &[(CT, Key::Num2)], |a, c| a.satir_ucuna_git(c, false)),
	k("video/focus_seek", "Seçilen satıra otomatik git", "Video|Git", Her, &[(CT, Key::Space)], |a, _| a.ayar_cevir("Video/Subtitle Sync", "Seçilen satıra otomatik git")),
	k("video/frame/save", "Altyazılı kaydet…", "Video|Kare görüntüsü", V, &[], |a, c| a.kare_kaydet(c, KareTuru::Altyazili)),
	k("video/frame/save/raw", "Altyazısız kaydet…", "Video|Kare görüntüsü", V, &[], |a, c| a.kare_kaydet(c, KareTuru::Ham)),
	k("video/frame/save/subs", "Yalnız altyazıyı kaydet…", "Video|Kare görüntüsü", V, &[], |a, c| a.kare_kaydet(c, KareTuru::YalnizAltyazi)),
	k("video/frame/copy", "Altyazılı kopyala", "Video|Kare görüntüsü", V, &[], |a, c| a.kare_kopyala(c, KareTuru::Altyazili)),
	k("video/frame/copy/raw", "Altyazısız kopyala", "Video|Kare görüntüsü", V, &[], |a, c| a.kare_kopyala(c, KareTuru::Ham)),
	k("video/frame/copy/subs", "Yalnız altyazıyı kopyala", "Video|Kare görüntüsü", V, &[], |a, c| a.kare_kopyala(c, KareTuru::YalnizAltyazi)),
	k("video/copy_coordinates", "İmleç koordinatını kopyala", "Video", V, &[], |a, c| a.koordinat_kopyala(c)),
	k("video/zoom/in", "Yakınlaştır", "Video|Ölçek", V, &[(CT, Key::Plus)], |a, _| a.video_yakinlastir(true)),
	k("video/zoom/out", "Uzaklaştır", "Video|Ölçek", V, &[(CT, Key::Minus)], |a, _| a.video_yakinlastir(false)),
	k("video/zoom/50", "%50", "Video|Ölçek", V, &[], |a, _| a.video_olcek(Some(50))),
	k("video/zoom/100", "%100", "Video|Ölçek", V, &[], |a, _| a.video_olcek(Some(100))),
	k("video/zoom/200", "%200", "Video|Ölçek", V, &[], |a, _| a.video_olcek(Some(200))),
	k("video/zoom/fit", "Sığdır", "Video|Ölçek", V, &[], |a, _| a.video_olcek(None)),
	k("video/aspect/default", "Kaynak", "Video|En-boy oranı", V, &[], |a, _| a.video_oran(None)),
	k("video/aspect/full", "4:3", "Video|En-boy oranı", V, &[], |a, _| a.video_oran(Some(4.0 / 3.0))),
	k("video/aspect/wide", "16:9", "Video|En-boy oranı", V, &[], |a, _| a.video_oran(Some(16.0 / 9.0))),
	k("video/aspect/cinematic", "2.35:1", "Video|En-boy oranı", V, &[], |a, _| a.video_oran(Some(2.35))),
	k("video/aspect/custom", "Özel…", "Video|En-boy oranı", V, &[], |a, _| a.oran_ac()),
	k("video/pan_reset", "Videoyu ortala", "Video", V, &[], |a, _| a.ek.video_ortala = true),
	k("video/show_overscan", "Güvenli alan maskesi", "Video", Her, &[], |a, _| a.ayar_cevir("Video/Overscan Mask", "Güvenli alan maskesi")),
	k("video/tool/cross", "Artı imleç (çift tık konumlar)", "Video|Görsel araçlar", V, &[(YOK, Key::A)], |a, _| a.arti_sec()),
	k("video/tool/drag", "Taşı", "Video|Görsel araçlar", V, &[(YOK, Key::S)], |a, _| a.gorsel_arac(Arac::Tasi)),
	k("video/pos_move", "\\pos ↔ \\move", "Video|Görsel araçlar", V, &[], |a, _| a.secilide_move_cevir()),
	k("video/tool/scale", "Ölçekle", "Video|Görsel araçlar", V, &[(YOK, Key::G)], |a, _| a.gorsel_arac(Arac::Olcek)),
	k("video/tool/rotate/z", "Z ekseninde döndür", "Video|Görsel araçlar", V, &[(YOK, Key::D)], |a, _| a.gorsel_arac(Arac::ZDondur)),
	k("video/tool/rotate/xy", "XY ekseninde döndür", "Video|Görsel araçlar", V, &[(YOK, Key::F)], |a, _| a.gorsel_arac(Arac::XY)),
	k("video/tool/perspective", "Perspektif", "Video|Görsel araçlar", V, &[(YOK, Key::K)], |a, _| a.gorsel_arac(Arac::Perspektif)),
	k("video/tool/perspective/plane", "Dış düzlem", "Video|Perspektif kipi", V, &[], |a, _| a.perspektif_kipi(PerspektifKip::Dis)),
	k("video/tool/perspective/lock_outer", "Dışı kilitle", "Video|Perspektif kipi", V, &[], |a, _| a.perspektif_kipi(PerspektifKip::Kilit)),
	k("video/tool/perspective/grid", "3B ızgara", "Video|Perspektif kipi", V, &[], |a, _| a.perspektif_kipi(PerspektifKip::Izgara)),
	k("video/tool/perspective/orgmode/center", "\\org ortada", "Video|Perspektif kipi", V, &[], |a, _| a.perspektif_kipi(PerspektifKip::Merkez(0))),
	k("video/tool/perspective/orgmode/nofax", "\\fax'sız \\org", "Video|Perspektif kipi", V, &[], |a, _| a.perspektif_kipi(PerspektifKip::Merkez(1))),
	k("video/tool/perspective/orgmode/keep", "\\org'u koru", "Video|Perspektif kipi", V, &[], |a, _| a.perspektif_kipi(PerspektifKip::Merkez(2))),
	k("video/tool/perspective/orgmode/cycle", "Sonraki \\org kipi", "Video|Perspektif kipi", V, &[], |a, _| a.perspektif_kipi(PerspektifKip::Sonraki)),
	k("video/tool/clip", "Dikdörtgen kırpma", "Video|Görsel araçlar", V, &[(YOK, Key::H)], |a, _| a.gorsel_arac(Arac::Clip)),
	k("video/tool/vector_clip", "Vektör kırpma", "Video|Görsel araçlar", V, &[(YOK, Key::J)], |a, _| a.gorsel_arac(Arac::Vektor)),
	k("video/tool/vclip/drag", "Noktaları sürükle", "Video|Vektör kırpma kipi", V, &[], |a, _| a.vektor_kipi_sec(VektorKip::Surukle)),
	k("video/tool/vclip/line", "Çizgi ekle", "Video|Vektör kırpma kipi", V, &[], |a, _| a.vektor_kipi_sec(VektorKip::Cizgi)),
	k("video/tool/vclip/bicubic", "Eğri ekle", "Video|Vektör kırpma kipi", V, &[], |a, _| a.vektor_kipi_sec(VektorKip::Egri)),
	k("video/tool/vclip/convert", "Çizgi / eğri dönüştür", "Video|Vektör kırpma kipi", V, &[], |a, _| a.vektor_kipi_sec(VektorKip::Donustur)),
	k("video/tool/vclip/insert", "Nokta ekle", "Video|Vektör kırpma kipi", V, &[], |a, _| a.vektor_kipi_sec(VektorKip::Ekle)),
	k("video/tool/vclip/remove", "Nokta sil", "Video|Vektör kırpma kipi", V, &[], |a, _| a.vektor_kipi_sec(VektorKip::Sil)),
	k("video/tool/vclip/freehand", "Serbest çizim", "Video|Vektör kırpma kipi", V, &[], |a, _| a.vektor_kipi_sec(VektorKip::Serbest)),
	k("video/tool/vclip/freehand_smooth", "Yumuşak serbest çizim", "Video|Vektör kırpma kipi", V, &[], |a, _| a.vektor_kipi_sec(VektorKip::SerbestYumusak)),
	k("timecode/open", "Timecode aç…", "Video|Zaman dosyaları", V, &[], |a, _| a.tarayici_ac(SecimTur::Timecodes)),
	k("timecode/save", "Timecode kaydet…", "Video|Zaman dosyaları", V, &[], |a, _| a.zaman_dosyasi_kaydet(true)),
	k("timecode/close", "Timecode kapat", "Video|Zaman dosyaları", V, &[], |a, _| a.zaman_dosyasi_kapat(true)),
	k("keyframe/open", "Ana kare dosyası aç…", "Video|Zaman dosyaları", V, &[], |a, _| a.tarayici_ac(SecimTur::Keyframes)),
	k("keyframe/save", "Ana kareleri kaydet…", "Video|Zaman dosyaları", V, &[], |a, _| a.zaman_dosyasi_kaydet(false)),
	k("keyframe/close", "Ana kare dosyasını kapat", "Video|Zaman dosyaları", V, &[], |a, _| a.zaman_dosyasi_kapat(false)),
	// Ses
	k("audio/open", "Ses aç…", "Ses", Her, &[], |a, _| a.tarayici_ac(SecimTur::Ses)),
	k("audio/open/video", "Videonun sesini aç", "Ses", V, &[], |a, _| a.videonun_sesini_ac()),
	k("audio/open/blank", "Sessiz ses", "Ses", Her, &[], |a, _| a.bos_ses_ac(false)),
	k("audio/open/noise", "Gürültü", "Ses", Her, &[], |a, _| a.bos_ses_ac(true)),
	k("audio/reload", "Sesi yeniden yükle", "Ses", Ses, &[], |a, _| {
		if let Some(yol) = a.audio.as_ref().map(|s| s.path.clone()) { a.ses_ac(&yol); }
	}),
	k("audio/close", "Sesi kapat", "Ses", Ses, &[], |a, _| a.ses_kapat()),
	k("audio/save/clip", "Seçimi WAV olarak kaydet…", "Ses", Ses, &[], |a, _| a.ses_klibi_kaydet()),
	k("audio/play/selection", "Seçimi oynat", "Ses|Oynat", Ses, &[(YOK, Key::S)], |a, _| a.ses_cal(Cal::Secim)),
	k("audio/play/line", "Satırı oynat", "Ses|Oynat", Ses, &[(YOK, Key::R)], |a, _| a.ses_cal(Cal::Satir)),
	k("audio/play/current", "Seçimi oynat (değişikliği izlemeden)", "Ses|Oynat", Ses, &[], |a, _| a.ses_cal(Cal::Imlec)),
	k("audio/play/selection/before", "Seçimden önceki 500 ms", "Ses|Oynat", Ses, &[(YOK, Key::Q)], |a, _| a.ses_cal(Cal::Once)),
	k("audio/play/selection/after", "Seçimden sonraki 500 ms", "Ses|Oynat", Ses, &[(YOK, Key::W)], |a, _| a.ses_cal(Cal::Sonra)),
	k("audio/play/selection/begin", "Seçimin ilk 500 ms'si", "Ses|Oynat", Ses, &[(YOK, Key::E)], |a, _| a.ses_cal(Cal::Bas)),
	k("audio/play/selection/end", "Seçimin son 500 ms'si", "Ses|Oynat", Ses, &[(YOK, Key::D)], |a, _| a.ses_cal(Cal::Son)),
	k("audio/play/to_end", "Seçimden sona kadar", "Ses|Oynat", Ses, &[(YOK, Key::T)], |a, _| a.ses_cal(Cal::Tamami)),
	k("audio/play/toggle", "Oynat / Durdur", "Ses|Oynat", Ses, &[(YOK, Key::B)], |a, _| a.ses_cevir()),
	k("audio/stop", "Durdur", "Ses|Oynat", Ses, &[(YOK, Key::H)], |a, _| a.stop_timeline_playback()),
	k("audio/commit", "Zamanı işle", "Ses", Ses, &[(YOK, Key::G)], |a, _| a.ses_isle(None, false)),
	k("audio/commit/default", "İşle, sonrakine varsayılan süre ver", "Ses", Ses, &[(SH, Key::G)], |a, _| a.ses_isle(Some(true), true)),
	k("audio/commit/next", "İşle ve sonraki satıra geç", "Ses", Ses, &[], |a, _| a.ses_isle(Some(true), false)),
	k("audio/commit/stay", "İşle ve satırda kal", "Ses", Ses, &[], |a, _| a.ses_isle(Some(false), false)),
	k("audio/go_to", "Seçime git", "Ses", Ses, &[], |a, _| a.sesi_satira_kaydir()),
	k("audio/scroll/left", "Sola kaydır", "Ses", Ses, &[(YOK, Key::A)], |a, _| a.ses_kaydir(-1)),
	k("audio/scroll/right", "Sağa kaydır", "Ses", Ses, &[(YOK, Key::F)], |a, _| a.ses_kaydir(1)),
	k("audio/view/spectrum", "Spektrum", "Ses|Görünüm", Ses, &[], |a, _| a.ses_gorunumu(SesMod::Spektrum)),
	k("audio/view/waveform", "Dalga", "Ses|Görünüm", Ses, &[], |a, _| a.ses_gorunumu(SesMod::Dalga)),
	k("audio/opt/spectrum", "Spektrum / dalga", "", Ses, &[], |a, _| {
		let spektrum = a.audio.as_ref().is_some_and(|ses| ses.mod_ == SesMod::Spektrum);
		a.ses_gorunumu(if spektrum { SesMod::Dalga } else { SesMod::Spektrum });
	}),
	k("audio/opt/vertical_link", "Dikey yakınlaştırmayı ses düzeyine bağla", "Ses|Seçenekler", Her, &[], |a, _| a.ayar_cevir("Audio/Link", "Kaydırıcı bağı")),
	k("app/toggle/global_hotkeys", "Genel kısayol kipi (sayı tuş takımı)", "Ses|Seçenekler", Her, &[],
		|a, _| a.ayar_cevir("Audio/Medusa Timing Hotkeys", "Genel kısayol kipi")),
	k("audio/opt/autocommit", "Değişikliği hemen işle", "Ses|Seçenekler", Her, &[], |a, _| a.ayar_cevir("Audio/Auto/Commit", "Değişikliği hemen işle")),
	k("audio/opt/autonext", "İşleyince sonraki satıra geç", "Ses|Seçenekler", Her, &[], |a, _| a.ayar_cevir("Audio/Next Line on Commit", "İşleyince sonraki satıra geç")),
	k("audio/opt/autoscroll", "Seçilen satıra kaydır", "Ses|Seçenekler", Her, &[], |a, _| a.ayar_cevir("Audio/Auto/Scroll", "Seçilen satıra kaydır")),
	// Otomasyon
	k("am/manager", "Otomasyon yöneticisi…", "Otomasyon", Her, &[], |a, _| a.lua_window = true),
	k("am/reload", "Betikleri yeniden yükle", "Otomasyon", Her, &[], |a, _| a.betikleri_yenile()),
	k("am/reload/autoload", "Otomatik yüklenen betikleri tara", "Otomasyon", Her, &[], |a, _| a.betikleri_tara()),
	// Görünüm
	k("app/display/full", "Tam görünüm", "Görünüm", Her, &[], |a, _| a.ek.gorunum = Gorunum::Tam),
	k("app/display/video_subs", "Video ve altyazı", "Görünüm", Her, &[], |a, _| a.ek.gorunum = Gorunum::VideoAltyazi),
	k("app/display/audio_subs", "Ses ve altyazı", "Görünüm", Her, &[], |a, _| a.ek.gorunum = Gorunum::SesAltyazi),
	k("app/display/subs", "Yalnız altyazı", "Görünüm", Her, &[], |a, _| a.ek.gorunum = Gorunum::Altyazi),
	k("grid/tags/show", "Olduğu gibi göster", "Görünüm|Satır listesinde etiketler", Her, &[], |a, _| a.etiket_gosterimi(0)),
	k("grid/tags/simplify", "Simgeyle göster", "Görünüm|Satır listesinde etiketler", Her, &[], |a, _| a.etiket_gosterimi(1)),
	k("grid/tags/hide", "Gizle", "Görünüm|Satır listesinde etiketler", Her, &[], |a, _| a.etiket_gosterimi(2)),
	k("grid/tag/cycle_hiding", "Sıradaki gösterim", "Görünüm|Satır listesinde etiketler", Her, &[], |a, _| {
		a.etiket_gosterimi((ayarlar::sayi("Subtitle/Grid/Hide Overrides") + 1) % 3);
	}),
	k("app/toggle/toolbar", "Araç çubuğu", "Görünüm", Her, &[], |a, _| a.ayar_cevir("App/Show Toolbar", "Araç çubuğu")),
	k("app/maximize", "Pencereyi büyüt", "Görünüm", Her, &[], |_, c| {
		let buyuk = c.input(|i| i.viewport().maximized.unwrap_or(false));
		c.send_viewport_cmd(egui::ViewportCommand::Maximized(!buyuk));
	}),
	k("app/minimize", "Pencereyi küçült", "Görünüm", Her, &[], |_, c| c.send_viewport_cmd(egui::ViewportCommand::Minimized(true))),
	k("app/options", "Tercihler…", "Görünüm", Her, &[(AL, Key::O)], |a, _| a.tercihleri_ac()),
	// Yardım
	k("help/contents", "Aegisub kılavuzu (İngilizce)", "Yardım", Her, &[], |_, c| {
		c.open_url(egui::OpenUrl::new_tab("https://aegisub.org/docs/latest/"));
	}),
	k("help/website", "Velnosub'ın GitHub sayfası", "Yardım", Her, &[], |_, c| {
		c.open_url(egui::OpenUrl::new_tab("https://github.com/velnoxy/velnosub"));
	}),
	k("help/bugs", "Hata bildir (GitHub)", "Yardım", Her, &[], |_, c| {
		c.open_url(egui::OpenUrl::new_tab("https://github.com/velnoxy/velnosub/issues"));
	}),
	k("help/update", "Güncellemeleri denetle", "Yardım", Her, &[], |a, c| a.guncelleme_denetle(c)),
	k("plugin/hydra", "HYDRA…", "Otomasyon|Eklentiler", S, &[(YOK, Key::F1)], |a, _| a.eklenti_ac("HYDRA")),
	k("plugin/gradient", "Geçişler (Gradient)…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("Geçişler")),
	k("plugin/fadeworks", "FadeWorks…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("FadeWorks")),
	k("plugin/necroscopy", "NecrosCopy…", "Otomasyon|Eklentiler", S, &[(YOK, Key::F7)], |a, _| a.eklenti_ac("NecrosCopy")),
	k("plugin/relocator", "Relocator…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("Relocator")),
	k("plugin/motion_tags", "Hareket ve biçim (Relocator)…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("Hareket")),
	k("plugin/shapery", "Shapery…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("Shapery")),
	k("plugin/significance", "Significance…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("Significance")),
	k("plugin/cleanup", "Temizlik (ScriptCleanup)…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("Temizlik")),
	k("plugin/motion", "Aegisub-Motion…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("Motion")),
	k("plugin/autoclip", "AutoClip…", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_ac("AutoClip")),
	k("plugin/repeat", "Son eklenti aracını yinele", "Otomasyon|Eklentiler", S, &[], |a, _| a.eklenti_tekrarla()),
	k("script/border", "Kenarlık ekleyici…", "Otomasyon|Betikler", S, &[],
		|a, _| a.ek.betik = Some(BetikPenceresi::Kenarlik(8))),
	k("script/shake", "Satırları salla…", "Otomasyon|Betikler", S, &[],
		|a, _| a.ek.betik = Some(BetikPenceresi::Salla(Default::default()))),
	k("script/actor_style", "Aktörü stile eşle", "Otomasyon|Betikler", Her, &[], |a, _| a.oyuncuyu_stile_esle()),
	k("script/clip_to_shape", "Klipten şekle", "Otomasyon|Betikler", S, &[(YOK, Key::F2)], |a, _| a.klip_islemi(KlipIslemi::Sekle)),
	k("script/shape_to_clip", "Şekilden klibe", "Otomasyon|Betikler", S, &[(YOK, Key::F3)], |a, _| a.klip_islemi(KlipIslemi::Klibe)),
	k("script/clip_frz", "Klipten \\frz", "Otomasyon|Betikler", S, &[(YOK, Key::F5)], |a, _| a.klip_islemi(KlipIslemi::Frz)),
	k("script/clip_fax", "Klipten \\fax", "Otomasyon|Betikler", S, &[(YOK, Key::F6)], |a, _| a.klip_islemi(KlipIslemi::Fax)),
	y(Action::Palette, "app/palette", "Komut paleti…", "Yardım", Her, |a, _| a.command_query = Some(String::new())),
	k("app/hotkeys", "Klavye kısayolları…", "Yardım", Her, &[], |a, _| a.hotkeys_window = true),
	k("app/log", "İşlem günlüğü", "Yardım", Her, &[], |a, _| a.ek.gunluk_acik = true),
	k("app/about", "Hakkında", "Yardım", Her, &[], |a, _| a.ek.hakkinda_acik = true),
];

/// Menüde önüne ayraç konan komutlar.
const AYRACLAR: &[&str] = &[
	"subtitle/save", "subtitle/properties", "app/new_window", "edit/line/cut", "edit/find_replace", "edit/clear",
	"edit/line/duplicate", "subtitle/select/all", "tool/style/manager", "grid/line/prev", "video/details", "video/play",
	"video/copy_coordinates", "audio/save/clip", "audio/commit", "audio/go_to", "app/toggle/toolbar", "app/options", "app/palette",
];

/// Tek tuşlu kısayolu yalnız video üstünde geçerli olan komutlar; aynı harf
/// başka yerde ses komutunundur.
pub(crate) fn video_baglami(kimlik: &str) -> bool {
	kimlik.starts_with("video/tool/")
}

/// Tuş basılı tutulunca yinelenen komutlar.
pub(crate) fn tekrarlanir(kimlik: &str) -> bool {
	["grid/line/", "grid/select/", "video/frame/next", "video/frame/prev", "time/length/", "time/start/", "audio/scroll/"]
		.iter().any(|onek| kimlik.starts_with(onek))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Bol { Ayni, Tahmin, Video }

#[derive(Clone, Copy)]
pub(super) enum Cal { Secim, Satir, Imlec, Once, Sonra, Bas, Son, Tamami }

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KareTuru { Ham, Altyazili, YalnizAltyazi }

extern "C" {
	fn velnosub_abi_events_reorder(h: c_int, sira: *const c_int, adet: c_int) -> c_int;
	fn velnosub_abi_fold_set(h: c_int, satir: c_int, deger: *const c_char) -> c_int;
	fn velnosub_abi_folds(h: c_int, veri: *mut std::ffi::c_void,
		al: unsafe extern "C" fn(*mut std::ffi::c_void, c_int, c_int, c_int, c_int)) -> c_int;
	fn velnosub_abi_audio_clip(h: c_int, bas: i64, adet: i64, yol: *const c_char) -> c_int;
}

/// ABI dönüşünü `Result`a çevirir (0 ve üstü başarı).
pub(super) fn abi(sonuc: c_int) -> Result<(), String> {
	if sonuc >= 0 { Ok(()) } else { Err(last_error()) }
}

pub(super) fn satir_yaz(h: c_int, i: usize, satir: &Satir) -> Result<(), String> {
	edit_line(h, i, &satir.metin)?;
	times_set(h, i, satir.bas.max(0), satir.son.max(satir.bas).max(0))?;
	meta_set(h, i, Some(&satir.stil), Some(&satir.oyuncu), Some(&satir.etki), Some(satir.yorum), Some(satir.katman))?;
	let [sol, sag, dikey] = satir.kenarlar;
	abi(unsafe { velnosub_abi_line_margins(h, i as c_int, sol, sag, dikey) })
}

pub(super) fn satir_koy(h: c_int, i: usize, satir: &Satir) -> Result<(), String> {
	satir_ekle(h, i, &satir.metin, &ms_ass(satir.bas), &ms_ass(satir.son), &satir.stil)?;
	satir_yaz(h, i, satir)
}

pub(super) fn komut_bul(kimlik: &str) -> Option<&'static Komut> { KOMUTLAR.iter().find(|komut| komut.kimlik == kimlik) }

pub(super) fn metin_kimligi(satir: usize) -> egui::Id { egui::Id::unique(("aegisub-metin", satir)) }

/// Bitişik satır grupları: [1,2,5] → [(1,2),(5,5)].
fn obekler(satirlar: &[usize]) -> Vec<(usize, usize)> {
	let mut cikti: Vec<(usize, usize)> = Vec::new();
	for &i in satirlar {
		match cikti.last_mut() {
			Some(obek) if obek.1 + 1 == i => obek.1 = i,
			_ => cikti.push((i, i)),
		}
	}
	cikti
}

fn kare_tam(zamanlar: &[i32], fps: f64, kare: i64) -> i64 {
	let sure = if fps > 0.0 { 1000.0 / fps } else { 40.0 };
	let son = zamanlar.len() as i64 - 1;
	i64::from(zamanlar[kare.clamp(0, son) as usize]) + ((kare - kare.clamp(0, son)) as f64 * sure).round() as i64
}

pub(super) struct KareCizelgesi { zamanlar: Vec<i32>, fps: f64 }

impl KareCizelgesi {
	pub(super) fn adet(&self) -> i64 { self.zamanlar.len() as i64 }
	/// Bu zamanda başlayan satırın ilk karesi; bitiş zamanında son karenin bir sonrası.
	pub(super) fn kare(&self, ms: i64) -> i64 {
		let son = self.adet() - 1;
		// Videodan uzun satırlar da kare kare bölünebilsin.
		if ms > kare_tam(&self.zamanlar, self.fps, son) { return (son + 1..).find(|&k| kare_tam(&self.zamanlar, self.fps, k) >= ms).unwrap_or(son); }
		self.zamanlar.partition_point(|&bas| i64::from(bas) < ms) as i64
	}
	pub(super) fn ms(&self, kare: i64) -> i64 {
		let (onceki, bu) = (kare_tam(&self.zamanlar, self.fps, kare - 1), kare_tam(&self.zamanlar, self.fps, kare));
		(onceki + (bu - onceki + 1) / 2).max(0)
	}
}

impl VideoSection {
	/// Karenin başlangıç zamanı; video sınırlarının dışında kare süresiyle uzatılır.
	fn kare_tam(&self, kare: i32) -> i64 { kare_tam(self.timeline(), self.fps, i64::from(kare)) }

	/// Video kapansa da geçerli kalan kare ↔ zaman çizelgesi.
	pub(super) fn kare_cizelgesi(&self) -> KareCizelgesi { KareCizelgesi { zamanlar: self.timeline()[..self.kareler as usize].to_vec(), fps: self.fps } }

	/// Satırın bu karede başlaması için zaman: önceki kareyle arasının ortası.
	/// Santisaniyeye yuvarlansa bile doğru karede kalır (Aegisub `vfr::START`).
	pub(super) fn bas_zamani(&self, kare: i32) -> i64 {
		let (onceki, bu) = (self.kare_tam(kare - 1), self.kare_tam(kare));
		(onceki + (bu - onceki + 1) / 2).max(0)
	}

	/// Satırın bu karede bitmesi için zaman (Aegisub `vfr::END`).
	pub(super) fn bitis_zamani(&self, kare: i32) -> i64 {
		let (bu, sonraki) = (self.kare_tam(kare), self.kare_tam(kare + 1));
		bu + (sonraki - bu + 1) / 2
	}

	fn tam_kare(&self, ms: i64) -> i32 {
		self.timeline().partition_point(|&bas| i64::from(bas) <= ms) as i32 - 1
	}

	pub(super) fn bas_karesi(&self, ms: i64) -> i32 { self.tam_kare(ms - 1) + 1 }
	pub(super) fn bitis_karesi(&self, ms: i64) -> i32 { self.tam_kare(ms - 1) }
}

impl GridApp {
	// ---- tablo: menü, palet, kısayol ----

	pub(super) fn kosul_uygun(&self, kosul: Kosul) -> bool {
		match kosul {
			Kosul::Her => true,
			Kosul::Satir => self.secili.is_some() || !self.marked_rows.is_empty(),
			Kosul::Video => self.video.is_some(),
			Kosul::Ses => self.audio.is_some(),
		}
	}

	pub(super) fn komut_calistir(&mut self, komut: &Komut, ctx: &egui::Context) {
		if self.kosul_uygun(komut.kosul) {
			(komut.is)(self, ctx);
		} else {
			self.note = match komut.kosul {
				Kosul::Satir => "Önce bir satır seç",
				Kosul::Video => "Önce bir video aç",
				_ => "Önce ses aç",
			}.into();
		}
		ctx.request_repaint();
	}

	pub(super) fn isaretli(&self, kimlik: &str) -> Option<bool> {
		let arac = |arac: Arac| self.typeset.as_ref().is_some_and(|typeset| typeset.arac == arac);
		let ayar = match kimlik {
			"video/focus_seek" => "Video/Subtitle Sync",
			"video/show_overscan" => "Video/Overscan Mask",
			"audio/opt/autocommit" => "Audio/Auto/Commit",
			"audio/opt/autonext" => "Audio/Next Line on Commit",
			"audio/opt/autoscroll" => "Audio/Auto/Scroll",
			"audio/opt/vertical_link" => "Audio/Link",
			"app/toggle/toolbar" => "App/Show Toolbar",
			_ => return Some(match kimlik {
				"app/display/full" => self.ek.gorunum == Gorunum::Tam,
				"app/display/video_subs" => self.ek.gorunum == Gorunum::VideoAltyazi,
				"app/display/audio_subs" => self.ek.gorunum == Gorunum::SesAltyazi,
				"app/display/subs" => self.ek.gorunum == Gorunum::Altyazi,
				"grid/tags/show" => ayarlar::sayi("Subtitle/Grid/Hide Overrides") == 0,
				"grid/tags/simplify" => ayarlar::sayi("Subtitle/Grid/Hide Overrides") == 1,
				"grid/tags/hide" => ayarlar::sayi("Subtitle/Grid/Hide Overrides") == 2,
				"video/detach" => self.ek.ayrik_video,
				"video/tool/cross" => self.typeset.is_none() && !self.ek.arti_gizli,
				"video/tool/drag" => arac(Arac::Tasi),
				"video/tool/scale" => arac(Arac::Olcek),
				"video/tool/rotate/z" => arac(Arac::ZDondur),
				"video/tool/rotate/xy" => arac(Arac::XY),
				"video/tool/perspective" => arac(Arac::Perspektif),
				"video/tool/clip" => arac(Arac::Clip),
				"video/tool/vector_clip" => arac(Arac::Vektor),
				"audio/karaoke" => self.ek.karaoke_acik,
				"audio/opt/spectrum" | "audio/view/spectrum" => self.audio.as_ref().is_some_and(|ses| ses.mod_ == SesMod::Spektrum),
				"audio/view/waveform" => self.audio.as_ref().is_some_and(|ses| ses.mod_ == SesMod::Dalga),
				_ => return None,
			}),
		};
		Some(ayarlar::acik(ayar))
	}

	pub(super) fn kisayol_metni(&self, ctx: &egui::Context, komut: &Komut) -> String {
		self.hotkeys.shortcuts(komut.yerlesik.unwrap_or(Action::Komut(komut.kimlik)))
			.first().map(|tus| ctx.format_shortcut(tus)).unwrap_or_default()
	}

	fn menu_ogesi(&mut self, ui: &mut egui::Ui, komut: &'static Komut) {
		let isaret = self.isaretli(komut.kimlik);
		let dugme = egui::Button::selectable(isaret == Some(true), komut.etiket)
			.shortcut_text(self.kisayol_metni(ui.ctx(), komut));
		if ui.add_enabled(self.kosul_uygun(komut.kosul), dugme).clicked() {
			let ctx = ui.ctx().clone();
			self.komut_calistir(komut, &ctx);
			ui.close();
		}
	}

	/// Bir üst menünün tablodaki bütün öğeleri; ardışık alt menüler gruplanır.
	pub(super) fn menu_ciz(&mut self, ui: &mut egui::Ui, menu: &str) {
		let ogeler: Vec<(&'static Komut, Option<&'static str>)> = KOMUTLAR.iter().filter_map(|komut| {
			let (ust, alt) = komut.menu.split_once('|').map_or((komut.menu, None), |(ust, alt)| (ust, Some(alt)));
			(ust == menu).then_some((komut, alt))
		}).collect();
		for grup in ogeler.chunk_by(|a, b| a.1.is_some() && a.1 == b.1) {
			if let Some(alt) = grup[0].1 {
				ui.menu_button(alt, |ui| for (komut, _) in grup { self.menu_ogesi(ui, komut); });
			} else {
				if AYRACLAR.contains(&grup[0].0.kimlik) { ui.separator(); }
				self.menu_ogesi(ui, grup[0].0);
			}
		}
	}

	/// Kısayolları ve pano olaylarını işler. `metinde`: bir metin alanı odakta.
	pub(super) fn kisayollari_isle(&mut self, ui: &egui::Ui) {
		let ctx = ui.ctx().clone();
		// Modal pencere açıkken arkadaki belge kısayolla değişmesin.
		if ctx.memory(|bellek| bellek.top_modal_layer().is_some()) { crate::medusa::al(); return; }
		self.tus_takimi_isle(&ctx);
		let odak = ctx.memory(|bellek| bellek.focused());
		// Düzenleme kutusunda Enter: sonraki satıra geç (Aegisub `SubtitleEditBox`).
		if self.ek.masaustu && odak.is_some() && odak == self.secili.map(metin_kimligi)
			&& ui.input_mut(|girdi| {
				// `consume_key` fazladan Shift'i yok sayar; Shift+Enter satır sonudur.
				let yalin = girdi.events.iter().any(|olay| matches!(olay,
					egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.is_none()));
				yalin && girdi.consume_key(Modifiers::NONE, Key::Enter)
			}) {
			self.satira_git(1, true);
			if let Some(i) = self.secili { ctx.memory_mut(|bellek| bellek.request_focus(metin_kimligi(i))); }
			return;
		}
		let metinde = odak.is_some();
		// Son tıklanan yer ses görüntüsüyse Enter işler, boşluk çalar (Aegisub `Audio`).
		if !metinde && self.audio.as_ref().is_some_and(|ses| ses.gosterge.odak) {
			let basildi = |tus| ui.input_mut(|girdi| girdi.modifiers.is_none() && girdi.consume_key(Modifiers::NONE, tus));
			if basildi(Key::Enter) { self.ses_isle(None, false); return; }
			if basildi(Key::Space) { self.ses_cal(Cal::Secim); return; }
			if basildi(Key::ArrowLeft) { self.satira_git(-1, false); return; }
			if basildi(Key::ArrowRight) { self.satira_git(1, false); return; }
		}
		let sesli = self.audio.is_some();
		let videoda = self.video.is_some() && self.ek.video_fare.is_some();
		// `<` egui'de tuş değildir, yalnız yazı olayı gelir (Aegisub `video/play/line`).
		if !metinde && ui.input(|girdi| girdi.events.iter().any(|olay| matches!(olay, egui::Event::Text(metin) if metin == "<"))) {
			if let Some(komut) = komut_bul("video/play/line").filter(|komut| self.kosul_uygun(komut.kosul)) {
				self.komut_calistir(komut, &ctx);
			}
		}
		let eylem = self.hotkeys.eslesen(ui, |eylem, degistirici, tus| {
			let yalin = !degistirici.command && !degistirici.alt;
			let komut = match eylem {
				Action::Komut(kimlik) => KOMUTLAR.iter().find(|komut| komut.kimlik == kimlik),
				_ => None,
			};
			// Tek harfli zamanlama tuşları yalnız ses açıkken geçerlidir.
			let ses_tusu = komut.is_some_and(|komut| komut.kosul == Kosul::Ses || komut.kimlik.starts_with("time/lead/")
				|| (komut.kimlik.starts_with("grid/line/") && matches!(tus, Key::Z | Key::X)));
			if yalin && ses_tusu && !sesli { return false; }
			// Aegisub "Video" bağlamı: araç harfleri yalnız fare videonun üstündeyken.
			if yalin && komut.is_some_and(|komut| video_baglami(komut.kimlik)) && !videoda { return false; }
			if !metinde { return true; }
			let islev = matches!(tus, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6
				| Key::F7 | Key::F8 | Key::F9 | Key::F10 | Key::F11 | Key::F12);
			// Metin alanının kendi düzenleme tuşlarına dokunma.
			let duzenleme = matches!(tus, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
				| Key::Delete | Key::Backspace | Key::Home | Key::End | Key::Enter | Key::Tab)
				|| matches!(eylem, Action::Undo | Action::Redo | Action::SelectAll);
			(islev || !yalin) && !duzenleme
		});
		match eylem {
			Some(Action::Komut(kimlik)) => {
				if let Some(komut) = KOMUTLAR.iter().find(|komut| komut.kimlik == kimlik) {
					self.komut_calistir(komut, &ctx);
				}
			}
			Some(eylem) => {
				if let Some(komut) = KOMUTLAR.iter().find(|komut| komut.yerlesik == Some(eylem)) {
					self.komut_calistir(komut, &ctx);
				}
			}
			None => {}
		}
		self.pano_olaylari(&ctx, metinde);
	}

	/// Genel kısayol kipinde sayı tuş takımını komuta çevirir; Ctrl+* kipi değiştirir.
	fn tus_takimi_isle(&mut self, ctx: &egui::Context) {
		if ctx.input_mut(|girdi| girdi.modifiers.command) { crate::medusa::al(); return; }
		for (tus, genisletilmis) in crate::medusa::al() {
			if !ayarlar::acik("Audio/Medusa Timing Hotkeys") { continue; }
			let Some(komut) = crate::medusa::komut(tus, genisletilmis).and_then(komut_bul) else { continue };
			// Aynı basışın egui'deki rakamı ya da Enter'ı metne yazılmasın.
			let rakam = (0x60..=0x69).contains(&tus).then(|| (tus - 0x60).to_string());
			ctx.input_mut(|girdi| girdi.events.retain(|olay| match (olay, &rakam) {
				(egui::Event::Text(metin), Some(rakam)) => metin != rakam,
				(egui::Event::Key { key, pressed: true, .. }, Some(rakam)) => key.name() != rakam,
				(egui::Event::Key { key, pressed: true, .. }, None) => *key != Key::Enter,
				_ => true,
			}));
			if self.kosul_uygun(komut.kosul) { self.komut_calistir(komut, ctx); }
		}
	}

	pub(super) fn guncelleme_denetle(&mut self, ctx: &egui::Context) {
		#[cfg(target_os = "android")]
		ctx.open_url(egui::OpenUrl::new_tab(crate::guncelleme::SAYFA));
		#[cfg(not(target_os = "android"))]
		{
			let uyandir = ctx.clone();
			self.ek.guncelleme_bekleyen = Some(crate::guncelleme::sor(move || uyandir.request_repaint()));
			self.ek.guncelleme = Some("Denetleniyor…".into());
		}
	}

	fn pano_olaylari(&mut self, ctx: &egui::Context, metinde: bool) {
		self.ek.yapistir = self.ek.yapistir.filter(|&(_, son)| ctx.cumulative_pass_nr() <= son);
		if metinde && self.ek.yapistir.is_none() { return; }
		let mut kopya = false;
		let mut kes = false;
		let mut pano = None;
		ctx.input_mut(|girdi| girdi.events.retain(|olay| match olay {
			egui::Event::Copy if !metinde => { kopya = true; false }
			egui::Event::Cut if !metinde => { kes = true; false }
			egui::Event::Paste(metin) => { pano = Some(metin.clone()); false }
			_ => true,
		}));
		if kopya || kes {
			self.satirlari_kopyala(ctx);
			if kes { self.satir_sil_tetik(); }
		}
		if let Some(metin) = pano {
			match self.ek.yapistir.take().map_or(Yapistir::Ekle, |(kip, _)| kip) {
				Yapistir::Ekle => self.satirlari_yapistir(&metin),
				Yapistir::Uzerine => self.uzerine_yapistir_ac(&metin),
			}
		}
	}

	pub(super) fn pano_iste(&mut self, ctx: &egui::Context, kip: Yapistir) {
		// Pano boşsa yapıştırma olayı hiç gelmez; istek birkaç kare sonra düşer.
		self.ek.yapistir = Some((kip, ctx.cumulative_pass_nr() + 5));
		ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
	}

	pub(super) fn ayar_cevir(&mut self, ad: &str, etiket: &str) {
		self.note = match ayarlar::cevir(ad) {
			Ok(acik) => format!("{etiket}: {}", if acik { "açık" } else { "kapalı" }),
			Err(hata) => hata,
		};
	}

	fn etiket_gosterimi(&mut self, kip: i64) {
		if let Err(hata) = ayarlar::yaz("Subtitle/Grid/Hide Overrides", &kip.to_string()).and_then(|()| ayarlar::kaydet()) {
			self.note = hata;
		}
	}

	// ---- satır yardımcıları ----

	pub(super) fn satir_al(&self, i: usize) -> Satir {
		let satir = &self.rows[i];
		Satir {
			bas: ass_ms(&satir.bas).unwrap_or(0),
			son: ass_ms(&satir.son).unwrap_or(0),
			metin: satir.text.clone(),
			stil: satir.stil.clone(),
			oyuncu: satir.oyuncu.clone(),
			etki: satir.etki.clone(),
			yorum: satir.yorum,
			katman: satir.katman,
			kenarlar: satir.kenarlar,
		}
	}

	pub(super) fn secim_yap(&mut self, satirlar: Vec<usize>, aktif: usize) {
		let adet = self.rows.len();
		self.marked_rows = satirlar.into_iter().filter(|&i| i < adet).collect();
		self.multi_select = self.marked_rows.len() > 1;
		self.secili = if self.marked_rows.contains(&aktif) || self.marked_rows.is_empty() {
			Some(aktif).filter(|&i| i < adet)
		} else {
			self.marked_rows.first().copied()
		};
		if !self.multi_select { self.marked_rows.clear(); }
		self.ek.capa = self.secili;
		self.ek.gridi_kaydir = true;
	}

	/// Satırları değiştirir; değişmeyenler yazılmaz ve hiçbiri değişmezse geçmişe adım eklenmez.
	pub(super) fn satirlari_duzenle(&mut self, satirlar: Vec<usize>, etiket: &str, mut degistir: impl FnMut(usize, &mut Satir)) -> bool {
		let yeni: BTreeMap<usize, Satir> = satirlar.into_iter().filter_map(|i| {
			let eski = self.satir_al(i);
			let mut satir = eski.clone();
			degistir(i, &mut satir);
			satir.bas = satir.bas.max(0);
			satir.son = satir.son.max(satir.bas);
			(satir != eski).then_some((i, satir))
		}).collect();
		if yeni.is_empty() {
			self.note = format!("{etiket}: değişecek satır yok");
			return false;
		}
		self.apply_row_batch(yeni.keys().copied().collect(), etiket, |h, i| satir_yaz(h, i, &yeni[&i]))
	}

	pub(super) fn secilileri_duzenle(&mut self, etiket: &str, degistir: impl FnMut(usize, &mut Satir)) -> bool {
		self.satirlari_duzenle(self.selected_rows(), etiket, degistir)
	}

	pub(super) fn varsayilan_satir(&self) -> Satir {
		Satir { son: ayarlar::sayi("Timing/Default Duration").max(100), stil: "Default".into(), ..Default::default() }
	}

	pub(super) fn satir_sil_tetik(&mut self) {
		let satirlar = self.selected_rows();
		let (Some(&ilk), Some(&son)) = (satirlar.first(), satirlar.last()) else {
			self.note = "Önce bir satır seç".into();
			return;
		};
		let adet = self.rows.len();
		let bos = self.varsayilan_satir();
		let aktif = if son + 1 < adet { son + 1 - satirlar.len() } else { ilk.saturating_sub(1) };
		if self.apply_document_edit(&format!("{} satır silindi", satirlar.len()), |h| {
			for &i in satirlar.iter().rev() { satir_sil(h, i)?; }
			if satirlar.len() == adet { satir_koy(h, 0, &bos)?; }
			Ok(())
		}) {
			self.secim_yap(vec![aktif], aktif);
		}
	}

	pub(super) fn satir_ekle_tetik(&mut self, cogalt: bool) {
		if !cogalt {
			self.satir_ekle_yerine(true, false);
			return;
		}
		let satirlar = self.selected_rows();
		if satirlar.is_empty() { return; }
		let kopyalar: Vec<(usize, Vec<Satir>)> = obekler(&satirlar).into_iter()
			.map(|(bas, son)| (son + 1, (bas..=son).map(|i| self.satir_al(i)).collect())).collect();
		let mut secim = Vec::new();
		let mut kayma = 0;
		for (yer, obek) in &kopyalar {
			secim.extend((0..obek.len()).map(|j| yer + kayma + j));
			kayma += obek.len();
		}
		if self.apply_document_edit(&format!("{} satır çoğaltıldı", satirlar.len()), |h| {
			for (yer, obek) in kopyalar.iter().rev() {
				for satir in obek.iter().rev() { satir_koy(h, *yer, satir)?; }
			}
			Ok(())
		}) {
			let aktif = secim[0];
			self.secim_yap(secim, aktif);
		}
	}

	/// Aegisub'ın ekleme kuralı: süre varsayılandır ama komşu satıra taşmaz.
	fn satir_ekle_yerine(&mut self, sonra: bool, video_zamani: bool) {
		if self.handle.is_none() { return; }
		let varsayilan = self.varsayilan_satir();
		let sure = varsayilan.son;
		let Some(i) = self.secili.filter(|&i| i < self.rows.len()) else {
			if self.apply_document_edit("Satır eklendi", |h| satir_koy(h, 0, &varsayilan)) { self.secim_yap(vec![0], 0); }
			return;
		};
		let aktif = self.satir_al(i);
		let mut yeni = Satir { stil: aktif.stil.clone(), ..varsayilan };
		if let Some(video) = self.video.as_ref().filter(|_| video_zamani) {
			yeni.bas = video.bas_zamani(video.frame);
			yeni.son = yeni.bas + sure;
		} else if sonra {
			let sinir = (i + 1 < self.rows.len()).then(|| self.satir_al(i + 1).bas).filter(|&bas| bas > aktif.son);
			yeni.bas = aktif.son;
			yeni.son = (aktif.son + sure).min(sinir.unwrap_or(i64::MAX));
		} else {
			let sinir = i.checked_sub(1).map(|j| self.satir_al(j).son).filter(|&son| son < aktif.bas);
			yeni.son = aktif.bas;
			yeni.bas = (aktif.bas - sure).max(sinir.unwrap_or(0));
		}
		let yer = i + usize::from(sonra);
		if self.apply_document_edit("Satır eklendi", |h| satir_koy(h, yer, &yeni)) { self.secim_yap(vec![yer], yer); }
	}

	pub(super) fn satira_git(&mut self, yon: isize, ekle: bool) {
		let gorunur = &self.ek.gorunur;
		if gorunur.is_empty() { return; }
		let hedef = match self.secili {
			None => gorunur[0],
			Some(i) => {
				let yer = gorunur.partition_point(|&satir| satir < i) as isize + yon;
				match usize::try_from(yer).ok().and_then(|yer| gorunur.get(yer)) {
					Some(&hedef) => hedef,
					None if ekle && yon > 0 => { self.satir_ekle_yerine(true, false); return; }
					None => return,
				}
			}
		};
		self.secim_yap(vec![hedef], hedef);
	}

	/// Listede `adim` satır ilerler, uçlarda durur; `uzat` seçimi çapadan genişletir.
	fn satira_atla(&mut self, adim: isize, uzat: bool) {
		let gorunur = &self.ek.gorunur;
		if gorunur.is_empty() { return; }
		let yer = self.secili.map_or(0, |i| gorunur.partition_point(|&satir| satir < i)) as isize;
		let hedef = gorunur[yer.saturating_add(adim).clamp(0, gorunur.len() as isize - 1) as usize];
		if uzat {
			self.satir_tikla(hedef, Modifiers::SHIFT);
			self.ek.gridi_kaydir = true;
		} else {
			self.secim_yap(vec![hedef], hedef);
		}
	}

	pub(super) fn satirlari_kopyala(&mut self, ctx: &egui::Context) {
		let satirlar = self.selected_rows();
		if satirlar.is_empty() { return; }
		let metin: Vec<String> = satirlar.iter().map(|&i| islemler::ass_dizgesi(&self.satir_al(i))).collect();
		ctx.copy_text(metin.join("\r\n"));
		self.note = format!("{} satır kopyalandı", satirlar.len());
	}

	fn satirlari_yapistir(&mut self, metin: &str) {
		let satirlar = islemler::pano_coz(metin, &self.varsayilan_satir());
		if satirlar.is_empty() { return; }
		let yer = self.secili.unwrap_or(self.rows.len());
		if self.apply_document_edit(&format!("{} satır yapıştırıldı", satirlar.len()), |h| {
			satirlar.iter().rev().try_for_each(|satir| satir_koy(h, yer, satir))
		}) {
			self.secim_yap((yer..yer + satirlar.len()).collect(), yer);
		}
	}

	fn uzerine_yapistir_ac(&mut self, metin: &str) {
		let satirlar = islemler::pano_coz(metin, &self.varsayilan_satir());
		if satirlar.is_empty() { self.note = "Panoda satır yok".into(); return; }
		let kayit: Vec<bool> = ayarlar::metin("Tool/Paste Lines Over/Fields").lines().map(|alan| alan == "1").collect();
		let mut alanlar = [false; 11];
		if kayit.len() == alanlar.len() { alanlar.copy_from_slice(&kayit); } else { alanlar[10] = true; }
		self.ek.uzerine = Some((satirlar, alanlar));
	}

	pub(super) fn uzerine_yapistir(&mut self, kaynak: &[Satir], alanlar: &[bool; 11]) {
		let secili = self.selected_rows();
		let Some(&ilk) = secili.first() else { return };
		// Tek satır seçiliyse aşağı doğru devam eder; tek kaynak bütün seçime yazılır.
		let hedefler: Vec<usize> = if secili.len() == 1 {
			(ilk..self.rows.len()).take(kaynak.len()).collect()
		} else if kaynak.len() == 1 {
			secili
		} else {
			secili.into_iter().take(kaynak.len()).collect()
		};
		let eslesme: BTreeMap<usize, usize> = hedefler.iter().enumerate()
			.map(|(sira, &i)| (i, if kaynak.len() == 1 { 0 } else { sira })).collect();
		self.satirlari_duzenle(hedefler, "Üzerine yapıştırıldı", |i, satir| {
			islemler::uzerine_yaz(satir, &kaynak[eslesme[&i]], alanlar);
		});
	}

	fn ozgun_metni_yaz(&mut self) {
		let Some(i) = self.secili else { return };
		let Some(ozgun) = self.source_rows.get(&self.rows[i].id).cloned() else {
			self.note = "Bu satırın özgün metni yok".into();
			return;
		};
		self.satirlari_duzenle(vec![i], "Özgün metin geri yazıldı", |_, satir| satir.metin.clone_from(&ozgun));
	}

	fn ozgun_metni_ekle(&mut self, ctx: &egui::Context) {
		let Some(i) = self.secili else { return };
		let Some(ozgun) = self.source_rows.get(&self.rows[i].id).cloned() else {
			self.note = "Bu satırın özgün metni yok".into();
			return;
		};
		let metin = &self.rows[i].text;
		let secim = self.metin_secimi(ctx).unwrap_or(0..0);
		let aralik = islemler::bayt_konumu(metin, secim.start)..islemler::bayt_konumu(metin, secim.end);
		self.satirlari_duzenle(vec![i], "Özgün metin eklendi", |_, satir| satir.metin.replace_range(aralik.clone(), &ozgun));
	}

	// ---- birleştir, böl, sırala ----

	fn satirlari_birlestir(&mut self, kip: Birlestir) {
		let secili = self.selected_rows();
		if secili.len() < 2 { self.note = "En az iki satır seç".into(); return; }
		let satirlar: Vec<Satir> = secili.iter().map(|&i| self.satir_al(i)).collect();
		let Some(sonuc) = islemler::birlestir(&satirlar, kip) else { return };
		if self.apply_document_edit("Satırlar birleştirildi", |h| {
			for &i in secili[1..].iter().rev() { satir_sil(h, i)?; }
			satir_yaz(h, secili[0], &sonuc)
		}) {
			self.secim_yap(vec![secili[0]], secili[0]);
		}
	}

	fn yeniden_birlestir(&mut self) {
		let mut secili = self.selected_rows();
		if secili.len() < 2 { self.note = "En az iki satır seç".into(); return; }
		secili.sort_by_key(|&i| self.satir_al(i).bas);
		let satirlar: Vec<Satir> = secili.iter().map(|&i| self.satir_al(i)).collect();
		let mut sonuc: Vec<(usize, Option<Satir>)> = secili.iter().copied().zip(islemler::yeniden_birlestir(&satirlar)).collect();
		sonuc.sort_by_key(|(i, _)| *i);
		if self.apply_document_edit("Bindirilmiş satırlar ayrıldı", |h| {
			for (i, satir) in sonuc.iter().rev() {
				match satir { Some(satir) => satir_yaz(h, *i, satir)?, None => satir_sil(h, *i)? }
			}
			Ok(())
		}) {
			let mut silinen = 0;
			let mut kalan = Vec::new();
			for (i, satir) in &sonuc {
				if satir.is_some() { kalan.push(i - silinen); } else { silinen += 1; }
			}
			let aktif = kalan.first().copied().unwrap_or(0);
			self.secim_yap(kalan, aktif);
		}
	}

	/// Düzenleme kutusundaki seçim (karakter olarak); kutu hiç açılmadıysa `None`.
	pub(super) fn metin_secimi(&self, ctx: &egui::Context) -> Option<std::ops::Range<usize>> {
		let durum = egui::TextEdit::load_state(ctx, metin_kimligi(self.secili?))?;
		let aralik = durum.cursor.char_range()?.as_sorted_char_range();
		Some(aralik.start.0..aralik.end.0)
	}

	fn imlecten_bol(&mut self, ctx: &egui::Context, kip: Bol) {
		let Some(i) = self.secili else { return };
		let Some(imlec) = self.metin_secimi(ctx).map(|secim| secim.start) else {
			self.note = "Metin kutusunda bölünecek yere tıkla".into();
			return;
		};
		let mut ilk = self.satir_al(i);
		let mut ikinci = ilk.clone();
		(ilk.metin, ikinci.metin) = islemler::imlecten_bol(&ilk.metin, imlec);
		let sinir = match kip {
			Bol::Ayni => None,
			Bol::Tahmin => {
				let say = |metin: &str| islemler::etiketsiz(metin).chars().count() as i64;
				let (a, b) = (say(&ilk.metin), say(&ikinci.metin));
				Some(ilk.bas + (ilk.son - ilk.bas) * a / (a + b).max(1))
			}
			Bol::Video => self.video.as_ref().map(|video| {
				video.bitis_zamani(video.frame).clamp(ilk.bas, ilk.son)
			}),
		};
		if let Some(sinir) = sinir { ilk.son = sinir; ikinci.bas = sinir; }
		if self.apply_document_edit("Satır bölündü", |h| { satir_yaz(h, i, &ilk)?; satir_koy(h, i + 1, &ikinci) }) {
			self.secim_yap(vec![i, i + 1], i);
		}
	}

	fn kareden_bol(&mut self, once: bool) {
		let Some(video) = self.video.as_ref() else { return };
		let kare = video.frame;
		let mut degisim = Vec::new();
		for i in self.selected_rows() {
			let mut eski = self.satir_al(i);
			let mut yeni = eski.clone();
			let (ilk, son) = (video.bas_karesi(eski.bas), video.bitis_karesi(eski.son));
			// Satırın ucundaki karede bölmek sıfır süreli satır üretirdi.
			if kare == if once { ilk } else { son } { continue; }
			if kare < ilk || kare > son {
				// Kare satırın dışında: yeni satır yalnız bu kareyi kaplar.
				yeni.bas = video.bas_zamani(kare);
				yeni.son = video.bitis_zamani(kare);
			} else if once {
				eski.son = video.bitis_zamani(kare - 1).max(eski.bas);
				yeni.bas = video.bas_zamani(kare);
			} else {
				eski.son = video.bitis_zamani(kare);
				yeni.bas = video.bas_zamani(kare + 1).min(yeni.son);
			}
			degisim.push((i, eski, yeni));
		}
		if degisim.is_empty() {
			self.note = format!("Bölünemedi: video satırın {} karesinde", if once { "ilk" } else { "son" });
			return;
		}
		if self.apply_document_edit("Satırlar karede bölündü", |h| {
			for (i, eski, yeni) in degisim.iter().rev() {
				satir_yaz(h, *i, eski)?;
				satir_koy(h, i + 1, yeni)?;
			}
			Ok(())
		}) {
			let yeniler: Vec<usize> = degisim.iter().enumerate().map(|(sira, (i, ..))| i + sira + 1).collect();
			let aktif = yeniler[0];
			self.secim_yap(yeniler, aktif);
		}
	}

	fn hecelere_bol(&mut self) {
		let bolunen: Vec<(usize, Vec<Satir>)> = self.selected_rows().into_iter()
			.filter_map(|i| Some((i, islemler::hecelere_bol(&self.satir_al(i))?))).collect();
		if bolunen.is_empty() { self.note = "Seçimde en az iki heceli karaoke satırı yok".into(); return; }
		if self.apply_document_edit("Satırlar hecelere bölündü", |h| {
			for (i, heceler) in bolunen.iter().rev() {
				satir_yaz(h, *i, &heceler[0])?;
				for hece in heceler[1..].iter().rev() { satir_koy(h, i + 1, hece)?; }
			}
			Ok(())
		}) {
			let ilk = bolunen[0].0;
			self.secim_yap(vec![ilk], ilk);
		}
	}

	/// `sira[yeni] = eski` düzenini uygular; seçim satırlarla birlikte taşınır.
	fn yeniden_sirala(&mut self, sira: &[usize], etiket: &str) {
		if sira.iter().enumerate().all(|(yeni, &eski)| yeni == eski) {
			self.note = format!("{etiket}: sıra zaten böyle");
			return;
		}
		let secili = self.selected_rows();
		let aktif = self.secili;
		let c_sira: Vec<c_int> = sira.iter().map(|&i| i as c_int).collect();
		if self.apply_document_edit(etiket, |h| {
			abi(unsafe { velnosub_abi_events_reorder(h, c_sira.as_ptr(), c_sira.len() as c_int) })
		}) {
			let mut yeni_yer = vec![0; sira.len()];
			for (yeni, &eski) in sira.iter().enumerate() { yeni_yer[eski] = yeni; }
			let secim = secili.into_iter().map(|i| yeni_yer[i]).collect();
			self.secim_yap(secim, aktif.map_or(0, |i| yeni_yer[i]));
		}
	}

	fn sirala(&mut self, alan: Sirala, yalniz_secili: bool) {
		let satirlar: Vec<Satir> = (0..self.rows.len()).map(|i| self.satir_al(i)).collect();
		let secili = self.selected_rows();
		if yalniz_secili && secili.len() < 2 { self.note = "En az iki satır seç".into(); return; }
		let sira = islemler::sirala(&satirlar, alan, yalniz_secili.then_some(&secili));
		self.yeniden_sirala(&sira, "Satırlar sıralandı");
	}

	fn takas(&mut self) {
		let [a, b] = self.selected_rows()[..] else { self.note = "Tam iki satır seç".into(); return };
		let mut sira: Vec<usize> = (0..self.rows.len()).collect();
		sira.swap(a, b);
		self.yeniden_sirala(&sira, "Satırlar takas edildi");
	}

	fn satirlari_tasi(&mut self, yukari: bool) {
		if let Some(sira) = islemler::tasi(self.rows.len(), &self.selected_rows(), yukari) {
			self.yeniden_sirala(&sira, "Satırlar taşındı");
		}
	}

	// ---- gruplar (katlama) ----

	pub(super) fn katlari_oku(&mut self) {
		unsafe extern "C" fn al(veri: *mut std::ffi::c_void, satir: c_int, taraf: c_int, kapali: c_int, kimlik: c_int) {
			(*veri.cast::<Vec<(usize, bool, bool, i32)>>()).push((satir as usize, taraf != 0, kapali != 0, kimlik));
		}
		let mut kayitlar: Vec<(usize, bool, bool, i32)> = Vec::new();
		if let Some(h) = self.handle {
			unsafe { velnosub_abi_folds(h, (&mut kayitlar as *mut Vec<_>).cast(), al) };
		}
		self.ek.katlar = islemler::katlari_kur(&kayitlar);
		self.ek.gorunur = islemler::gorunur_satirlar(self.rows.len(), &self.ek.katlar);
	}

	/// Grup kayıtlarını yazar; `None` grubu kaldırır.
	fn katlari_yaz(&mut self, degisim: Vec<(islemler::Kat, Option<bool>)>, etiket: &str) {
		if degisim.is_empty() { self.note = "Değişecek grup yok".into(); return; }
		self.apply_document_edit(etiket, |h| {
			for (kat, kapali) in &degisim {
				for (satir, taraf) in [(kat.bas, 0), (kat.son, 1)] {
					let deger = kapali.map(|kapali| CString::new(format!("{taraf};{};{}", u8::from(kapali), kat.kimlik)).unwrap());
					abi(unsafe { velnosub_abi_fold_set(h, satir as c_int, deger.as_ref().map_or(std::ptr::null(), |d| d.as_ptr())) })?;
				}
			}
			Ok(())
		});
	}

	fn kat_olustur(&mut self) {
		let secili = self.selected_rows();
		let (Some(&bas), Some(&son)) = (secili.first(), secili.last()) else { return };
		if !islemler::kat_eklenebilir(&self.ek.katlar, bas, son) {
			self.note = "Grup için en az iki satır seç; grup var olan bir grubu kesemez".into();
			return;
		}
		let kimlik = self.ek.katlar.iter().map(|kat| kat.kimlik).max().unwrap_or(0) + 1;
		self.katlari_yaz(vec![(islemler::Kat { bas, son, kapali: true, kimlik }, Some(true))], "Grup oluşturuldu");
		self.secim_yap(vec![bas], bas);
	}

	/// Etkin satırın en içteki grubu.
	fn etkin_kat(&self) -> Option<islemler::Kat> {
		let i = self.secili?;
		self.ek.katlar.iter().filter(|kat| kat.bas <= i && i <= kat.son).min_by_key(|kat| kat.son - kat.bas).cloned()
	}

	pub(super) fn kat_ayarla(&mut self, hepsi: bool, kapali: Option<bool>) {
		let katlar = if hepsi { self.ek.katlar.clone() } else { self.etkin_kat().into_iter().collect() };
		let bas = katlar.first().map(|kat| kat.bas).filter(|_| !hepsi);
		let degisim: Vec<_> = katlar.into_iter().filter_map(|kat| {
			let yeni = kapali.unwrap_or(!kat.kapali);
			(yeni != kat.kapali).then_some((kat, Some(yeni)))
		}).collect();
		self.katlari_yaz(degisim, "Grup görünümü değişti");
		if let Some(bas) = bas.filter(|_| self.secili.is_some_and(|i| self.ek.gorunur.binary_search(&i).is_err())) {
			self.secim_yap(vec![bas], bas);
		}
	}

	fn kat_kaldir(&mut self, hepsi: bool) {
		let katlar = if hepsi { self.ek.katlar.clone() } else { self.etkin_kat().into_iter().collect() };
		self.katlari_yaz(katlar.into_iter().map(|kat| (kat, None)).collect(), "Grup kaldırıldı");
	}

	fn gorunenleri_sec(&mut self) {
		let Some(ms) = self.video.as_ref().map(|video| i64::from(video.kare_zamani(video.frame))) else { return };
		let satirlar: Vec<usize> = (0..self.rows.len()).filter(|&i| {
			let satir = self.satir_al(i);
			!satir.yorum && satir.bas <= ms && ms < satir.son
		}).collect();
		let Some(&ilk) = satirlar.first() else { self.note = "Bu karede altyazı yok".into(); return };
		self.note = format!("{} satır seçildi", satirlar.len());
		self.secim_yap(satirlar, ilk);
	}

	// ---- biçim ----

	pub(super) fn stil_bul(&self, ad: &str) -> Option<&StyleRow> { self.stiller.iter().find(|stil| stil.name == ad) }

	fn bicim_cevir(&mut self, ctx: &egui::Context, ad: &str, alan: usize) {
		let secim = self.metin_secimi(ctx).unwrap_or(0..0);
		let varsayilan: Vec<bool> = self.selected_rows().iter().map(|&i| {
			self.stil_bul(&self.rows[i].stil).and_then(|stil| stil.flags.split(',').nth(alan).map(|b| b.trim() == "1")).unwrap_or(false)
		}).collect();
		let mut varsayilan = varsayilan.into_iter();
		self.secilileri_duzenle("Biçim değişti", |_, satir| {
			let stil = if varsayilan.next().unwrap_or(false) { "1" } else { "0" };
			let simdi = islemler::etiket_degeri(&satir.metin, secim.start, ad).unwrap_or_else(|| stil.into());
			let yeni = if simdi == "0" { "1" } else { "0" };
			satir.metin = islemler::etiket_uygula(&satir.metin, secim.clone(), ad, yeni, stil);
		});
	}

	// ---- zamanlama ----

	fn videoya_getir(&mut self, bas: bool) {
		let Some(ms) = self.video.as_ref().map(|v| if bas { v.bas_zamani(v.frame) } else { v.bitis_zamani(v.frame) }) else { return };
		self.secilileri_duzenle("Video karesine getirildi", |_, satir| {
			if bas { satir.bas = ms; satir.son = satir.son.max(ms); } else { satir.son = ms; satir.bas = satir.bas.min(ms); }
		});
	}

	fn sahneye_oturt(&mut self) {
		let Some(video) = self.video.as_ref() else { return };
		let kareler = video.keyframes();
		if kareler.is_empty() { self.note = "Ana kare bilgisi yok".into(); return; }
		let yer = kareler.partition_point(|&kare| kare <= video.frame);
		let onceki = yer.checked_sub(1).map_or(0, |i| kareler[i]);
		let sonraki = kareler.get(yer).copied().unwrap_or(video.kareler);
		let (bas, son) = (video.bas_zamani(onceki), video.bitis_zamani(sonraki - 1));
		self.secilileri_duzenle("Sahneye oturtuldu", |_, satir| { satir.bas = bas; satir.son = son; });
	}

	fn kareye_kaydir(&mut self) {
		let (Some(video), Some(i)) = (self.video.as_ref(), self.secili) else { return };
		let fark = video.bas_zamani(video.frame) - self.satir_al(i).bas;
		self.secilileri_duzenle("Geçerli kareye kaydırıldı", |_, satir| { satir.bas += fark; satir.son += fark; });
	}

	fn kesintisiz(&mut self, bas: bool) {
		let secili = self.selected_rows();
		let mut ciftler: BTreeMap<usize, usize> = BTreeMap::new();
		if let [tek] = secili[..] {
			// Tek satırda komşusuna bağlanır.
			if bas && tek > 0 { ciftler.insert(tek, tek - 1); }
			if !bas && tek + 1 < self.rows.len() { ciftler.insert(tek, tek + 1); }
		} else {
			for cift in secili.windows(2) {
				if bas { ciftler.insert(cift[1], cift[0]); } else { ciftler.insert(cift[0], cift[1]); }
			}
		}
		let zamanlar: BTreeMap<usize, i64> = ciftler.into_iter()
			.map(|(i, komsu)| (i, if bas { self.satir_al(komsu).son } else { self.satir_al(komsu).bas })).collect();
		self.satirlari_duzenle(zamanlar.keys().copied().collect(), "Zamanlar bitiştirildi", |i, satir| {
			if bas { satir.bas = zamanlar[&i].min(satir.son); } else { satir.son = zamanlar[&i].max(satir.bas); }
		});
	}

	fn pay_ekle(&mut self, one: bool, sona: bool) {
		let (on, son) = (ayarlar::sayi("Audio/Lead/IN"), ayarlar::sayi("Audio/Lead/OUT"));
		if self.ses_zamanini_degistir(|bas, bitis| (if one { bas - on } else { bas }, if sona { bitis + son } else { bitis })) { return; }
		self.secilileri_duzenle("Pay eklendi", |_, satir| {
			if one { satir.bas -= on; }
			if sona { satir.son += son; }
		});
	}

	fn ince_ayar(&mut self, bas: i64, son: i64, kaydir: bool) {
		if !kaydir && self.ses_zamanini_degistir(|eski_bas, eski_son| {
			let yeni_bas = (eski_bas + bas).min(eski_son);
			(yeni_bas, (eski_son + son).max(yeni_bas))
		}) { return; }
		if kaydir { self.sesle(|app, ses| app.ses_zamanini_isle(ses)); }
		let secili = self.selected_rows();
		let Some(&sonuncu) = secili.last() else { return };
		let hedef = if kaydir { (secili[0]..self.rows.len()).collect() } else { secili.clone() };
		self.satirlari_duzenle(hedef, "Zaman ince ayarı", |i, satir| {
			if secili.contains(&i) {
				satir.bas = (satir.bas + bas).min(satir.son);
				satir.son = (satir.son + son).max(satir.bas);
			} else if i > sonuncu {
				satir.bas += son;
				satir.son += son;
			}
		});
	}

	// ---- video ----

	fn oynat_duraklat(&mut self) {
		let oynuyor = self.video.as_ref().is_some_and(|video| video.oynat);
		self.oynat_komutu = Some(if oynuyor { OynatKomutu::Duraklat } else { OynatKomutu::Tam });
	}

	pub(super) fn video_git(&mut self, ctx: &egui::Context, kare: i32) {
		let Some(video) = self.video.as_mut() else { return };
		let hedef = kare.clamp(0, (video.kareler - 1).max(0));
		if hedef == video.frame { return; }
		video.frame = hedef;
		ctx.request_repaint();
	}

	fn kare_adimla(&mut self, ctx: &egui::Context, adim: i32) {
		self.stop_timeline_playback();
		let Some(kare) = self.video.as_ref().map(|video| video.frame) else { return };
		self.video_git(ctx, kare + adim);
		if ayarlar::acik("Audio/Plays When Stepping Video") {
			let aralik = self.video.as_ref().map(|v| (v.kare_tam(v.frame), v.kare_tam(v.frame + 1)));
			if let Some((bas, son)) = aralik {
				self.sesle(|app, ses| {
					let ilk = ms_ornek(bas, ses.rate);
					app.ses_oynat(ses, ilk, ms_ornek(son, ses.rate) - ilk);
				});
			}
		}
	}

	fn ana_kareye_git(&mut self, ctx: &egui::Context, ileri: bool) {
		self.stop_timeline_playback();
		let Some(video) = self.video.as_ref() else { return };
		let kareler = video.keyframes();
		let hedef = if ileri {
			kareler.get(kareler.partition_point(|&kare| kare <= video.frame)).copied().unwrap_or(video.kareler - 1)
		} else {
			kareler.partition_point(|&kare| kare < video.frame).checked_sub(1).map_or(0, |i| kareler[i])
		};
		self.video_git(ctx, hedef);
	}

	/// Satırın başlangıç ya da bitiş karesine; geçince komşu satıra ilerler.
	fn sinira_git(&mut self, ctx: &egui::Context, ileri: bool) {
		self.stop_timeline_playback();
		let (Some(video), Some(i)) = (self.video.as_ref(), self.secili) else { return };
		let kare = video.frame;
		let uclar = |satir: &Satir| [video.bas_karesi(satir.bas), video.bitis_karesi(satir.son)];
		let sec = |uclar: [i32; 2]| if ileri {
			uclar.into_iter().find(|&uc| uc > kare)
		} else {
			uclar.into_iter().rev().find(|&uc| uc < kare)
		};
		if let Some(hedef) = sec(uclar(&self.satir_al(i))) {
			self.video_git(ctx, hedef);
			return;
		}
		let komsu = if ileri { Some(i + 1).filter(|&j| j < self.rows.len()) } else { i.checked_sub(1) };
		let Some(komsu) = komsu else { return };
		let hedef = uclar(&self.satir_al(komsu))[usize::from(!ileri)];
		self.secim_yap(vec![komsu], komsu);
		self.ek.son_aktif = Some(self.rows[komsu].id); // otomatik gitme hedefi ezmesin
		self.video_git(ctx, hedef);
	}

	pub(super) fn satir_ucuna_git(&mut self, ctx: &egui::Context, bas: bool) {
		let (Some(video), Some(i)) = (self.video.as_ref(), self.secili) else { return };
		let satir = self.satir_al(i);
		let hedef = if bas { video.bas_karesi(satir.bas) } else { video.bitis_karesi(satir.son) };
		self.stop_timeline_playback();
		self.video_git(ctx, hedef);
	}

	pub(super) fn video_kapat(&mut self) {
		self.stop_timeline_playback();
		self.typeset = None;
		self.oniz = Oniz::default();
		if let Some(h) = self.handle { unsafe { velnosub_abi_render_close(h) }; }
		if let Some(video) = self.video.take() { unsafe { velnosub_abi_video_close(video.handle) }; }
		self.note = "Video kapatıldı".into();
	}

	fn video_olcek(&mut self, yuzde: Option<u16>) {
		if let Some(video) = self.video.as_mut() { video.olcek_yuzdesi = yuzde; }
	}

	pub(super) fn video_yakinlastir(&mut self, yakin: bool) {
		if let Some(video) = self.video.as_mut() {
			let simdi = video.olcek_yuzdesi.unwrap_or(100);
			video.olcek_yuzdesi = Some(if yakin { simdi + 13 } else { simdi.saturating_sub(13) }.clamp(13, 300));
		}
	}

	fn video_oran(&mut self, oran: Option<f32>) {
		if let Some(video) = self.video.as_mut() { video.preview_ratio = oran; }
	}

	pub(super) fn gorsel_arac(&mut self, arac: Arac) {
		let Some(i) = self.secili else { self.note = "Önce bir satır seç".into(); return };
		if self.typeset.is_none() { self.typeset_basla(i); }
		if let Some(typeset) = self.typeset.as_mut() { typeset.arac_sec(arac); }
	}

	/// Geçerli karenin görüntüsü. Altyazı katmanı video çözünürlüğünde üretilir.
	fn kare_resmi(&mut self, ctx: &egui::Context, tur: KareTuru) -> Result<egui::ColorImage, String> {
		let Some(video) = self.video.as_ref() else { return Err("Önce bir video aç".into()) };
		let (gen, yuk, ms) = (video.w, video.hgt, video.kare_zamani(video.frame));
		let mut resim = if tur == KareTuru::YalnizAltyazi {
			egui::ColorImage::filled([gen, yuk], Color32::TRANSPARENT)
		} else {
			(*video.resim_al(video.frame)?).clone()
		};
		if let Some(h) = self.handle.filter(|_| tur != KareTuru::Ham) {
			if self.oniz_hazirla(ctx, h, gen, yuk, true).is_none() {
				return Err(self.oniz.hata.clone().unwrap_or_else(|| "Altyazı önizlemesi açılamadı".into()));
			}
			let mut tampon = Vec::new();
			if cozucu::altyazi_ciz(h, ms, gen, yuk, &mut tampon)? > 0 {
				for (piksel, ust) in resim.pixels.iter_mut().zip(tampon.as_chunks::<4>().0) {
					if ust[3] == 0 { continue; }
					*piksel = piksel.blend(Color32::from_rgba_unmultiplied(ust[0], ust[1], ust[2], ust[3]));
				}
			}
		}
		Ok(resim)
	}

	fn kare_kopyala(&mut self, ctx: &egui::Context, tur: KareTuru) {
		self.note = match self.kare_resmi(ctx, tur) {
			Ok(resim) => { ctx.copy_image(resim); "Kare panoya kopyalandı".into() }
			Err(hata) => format!("Kare kopyalanamadı: {hata}"),
		};
	}

	fn kare_kaydet(&mut self, ctx: &egui::Context, tur: KareTuru) {
		let resim = match self.kare_resmi(ctx, tur) {
			Ok(resim) => resim,
			Err(hata) => { self.note = format!("Kare alınamadı: {hata}"); return }
		};
		let kare = self.video.as_ref().map_or(0, |video| video.frame);
		let ad = self.video.as_ref().and_then(|video| std::path::Path::new(&video.yol).file_stem()?.to_str().map(str::to_owned))
			.filter(|ad| !ad.starts_with('?')).unwrap_or_else(|| "kare".into());
		let klasor = self.yol_coz(&ayarlar::metin("Path/Screenshot"));
		let Some(yol) = self.kayit_yolu("Kareyi kaydet", &format!("{ad}_{kare:05}"), "png", "PNG görüntüsü", klasor) else { return };
		let yaz = || -> Result<(), String> {
			let dosya = std::io::BufWriter::new(std::fs::File::create(&yol).map_err(|hata| hata.to_string())?);
			let mut png = png::Encoder::new(dosya, resim.size[0] as u32, resim.size[1] as u32);
			png.set_color(png::ColorType::Rgba);
			png.set_depth(png::BitDepth::Eight);
			let baytlar: Vec<u8> = resim.pixels.iter().flat_map(|piksel| piksel.to_srgba_unmultiplied()).collect();
			let mut yazici = png.write_header().map_err(|hata| hata.to_string())?;
			yazici.write_image_data(&baytlar).map_err(|hata| hata.to_string())?;
			yazici.finish().map_err(|hata| hata.to_string())
		};
		self.note = match yaz() {
			Ok(()) => format!("Kare kaydedildi: {yol}"),
			Err(hata) => format!("Kare kaydedilemedi: {hata}"),
		};
	}

	fn koordinat_kopyala(&mut self, ctx: &egui::Context) {
		let Some((x, y)) = self.ek.video_fare else { self.note = "Önce fareyi videonun üzerine getir".into(); return };
		ctx.copy_text(format!("{x},{y}"));
		self.note = format!("Koordinat kopyalandı: {x},{y}");
	}

	pub(super) fn zaman_dosyasi_kaydet(&mut self, zaman: bool) {
		#[cfg(target_os = "android")]
		{ self.export_video_metadata(zaman); }
		#[cfg(not(target_os = "android"))]
		self.zaman_dosyasi_yaz(zaman);
	}

	#[cfg(not(target_os = "android"))]
	fn zaman_dosyasi_yaz(&mut self, zaman: bool) {
		let Some(video) = self.video.as_ref() else { return };
		let degerler = if zaman { video.timeline() } else { video.keyframes() };
		let icerik = crate::video_metadata::export(degerler, zaman);
		let ad = std::path::Path::new(&video.yol).file_stem().and_then(|ad| ad.to_str()).unwrap_or("video").to_owned();
		let son = if zaman { "timecodes" } else { "keyframes" };
		let Some(yol) = self.kayit_yolu("Zaman dosyasını kaydet", &format!("{ad}_{son}"), "txt", "Metin dosyası", None) else { return };
		self.note = match std::fs::write(&yol, icerik) {
			Ok(()) => format!("Kaydedildi: {yol}"),
			Err(hata) => format!("Kaydedilemedi: {hata}"),
		};
	}

	fn zaman_dosyasi_kapat(&mut self, zaman: bool) {
		self.stop_timeline_playback();
		if let Some(video) = self.video.as_mut() {
			if zaman { video.external_times = None; } else { video.external_keys = None; }
		}
		if zaman { self.ek.zaman_yolu.clear(); } else { self.ek.ana_kare_yolu.clear(); }
	}

	// ---- ses ----

	/// Ses bölümünü geçici olarak dışarı alıp `self` ile birlikte kullanır.
	pub(super) fn sesle<T>(&mut self, is: impl FnOnce(&mut Self, &mut AudioSection) -> T) -> Option<T> {
		let mut ses = self.audio.take()?;
		let sonuc = is(self, &mut ses);
		self.audio = Some(ses);
		Some(sonuc)
	}

	/// Etkin satırın ses üzerindeki, belki henüz işlenmemiş aralığı (örnek olarak).
	fn ses_araligi(&mut self) -> Option<(i64, i64)> {
		self.sesle(|app, ses| {
			app.ses_zamanini_tazele(ses);
			let (bas, son) = ses.zaman.aralik()?;
			Some((ms_ornek(bas, ses.rate), ms_ornek(son, ses.rate)))
		}).flatten()
	}

	fn ses_cal(&mut self, kip: Cal) {
		let Some((bas, son)) = self.ses_araligi() else { self.note = "Önce bir satır seç".into(); return };
		self.sesle(|app, ses| {
			let yarim = ms_ornek(500, ses.rate);
			let (bas, son) = match kip {
				Cal::Secim | Cal::Satir | Cal::Imlec => (bas, son),
				Cal::Once => ((bas - yarim).max(0), bas),
				Cal::Sonra => (son, son + yarim),
				Cal::Bas => (bas, son.min(bas + yarim)),
				Cal::Son => (bas.max(son - yarim), son),
				Cal::Tamami => (bas, ses.toplam),
			};
			app.ses_oynat(ses, bas, son - bas);
			// Bu ikisi çalarken bitiş taşınırsa ona uyar.
			if matches!(kip, Cal::Secim | Cal::Son) { ses.gosterge.calinan_son = Some(son); }
		});
	}

	fn ses_cevir(&mut self) {
		if self.audio.as_ref().is_some_and(|ses| ses.oynatma_denendi) { self.stop_timeline_playback(); } else { self.ses_cal(Cal::Secim); }
	}

	/// Bekleyen sınır değişikliklerini satıra yazar. `ilerle`: `None` ayara uyar.
	pub(super) fn ses_isle(&mut self, ilerle: Option<bool>, varsayilan_sure: bool) {
		let Some(i) = self.secili.filter(|&i| i < self.rows.len()) else { return };
		self.sesle(|app, ses| { app.ses_zamanini_tazele(ses); app.ses_zamanini_isle(ses); });
		if !ilerle.unwrap_or_else(|| ayarlar::acik("Audio/Next Line on Commit")) { return; }
		let bitis = self.satir_al(i).son;
		self.satira_git(1, true);
		let Some(yeni) = self.secili.filter(|&yeni| yeni != i) else { return };
		// Zamanı verilmemiş satıra önceki satırın sonundan başlayan bir öneri konur.
		if varsayilan_sure || self.satir_al(yeni).son == 0 {
			let sure = ayarlar::sayi("Timing/Default Duration");
			self.sesle(|app, ses| { app.ses_zamanini_tazele(ses); ses.zaman.ayarla(bitis, bitis + sure); });
		}
	}

	pub(super) fn sesi_satira_kaydir(&mut self) {
		if let Some(ses) = self.audio.as_mut() { ses.gosterge.kaydir = true; }
	}

	fn ses_kaydir(&mut self, yon: i64) {
		if let Some(ses) = self.audio.as_mut() {
			let adim = 128.0 * f64::from(ses.rate) / crate::audio_timing::saniye_pikseli(ayarlar::sayi("Audio/Zoom/Horizontal"));
			ses.d0 = (ses.d0 + yon * adim as i64).clamp(0, (ses.toplam - ses.adet).max(0));
		}
	}

	fn ses_gorunumu(&mut self, kip: SesMod) {
		let spektrum = kip == SesMod::Spektrum;
		if let Some(ses) = self.audio.as_mut() { ses.mod_ = kip; }
		if let Err(hata) = ayarlar::yaz("Audio/Spectrum", if spektrum { "1" } else { "0" }).and_then(|()| ayarlar::kaydet()) { self.note = hata; }
	}

	pub(super) fn ses_kapat(&mut self) {
		self.stop_timeline_playback();
		self.ses_win = false;
		if let Some(ses) = self.audio.take() { unsafe { velnosub_abi_audio_close(ses.handle) }; }
		self.note = "Ses kapatıldı".into();
	}

	fn videonun_sesini_ac(&mut self) {
		if let Some(yol) = self.video.as_ref().map(|video| video.yol.clone()) { self.ses_ac(&yol); }
	}

	fn ses_klibi_kaydet(&mut self) {
		let Some((bas, son)) = self.ses_araligi().filter(|(bas, son)| son > bas) else {
			self.note = "Kaydedilecek ses aralığını ya da satırı seç".into();
			return;
		};
		let Some((h, toplam)) = self.audio.as_ref().map(|ses| (ses.handle, ses.toplam)) else { return };
		let Some(yol) = self.kayit_yolu("Ses klibini kaydet", "klip", "wav", "WAV sesi", None) else { return };
		let son = son.min(toplam);
		self.note = match CString::new(yol.as_str()).map_err(|hata| hata.to_string())
			.and_then(|c_yol| abi(unsafe { velnosub_abi_audio_clip(h, bas, son - bas, c_yol.as_ptr()) })) {
			Ok(()) => format!("Ses klibi kaydedildi: {yol}"),
			Err(hata) => format!("Ses klibi kaydedilemedi: {hata}"),
		};
	}

	/// Sessiz ya da gürültülü ses: gerçek dosyası olmayan zamanlama için.
	fn bos_ses_ac(&mut self, gurultu: bool) {
		const HIZ: u32 = 8000;
		let video = self.video.as_ref().map_or(0, |video| i64::from(video.kare_zamani(video.kareler - 1)));
		let altyazi = (0..self.rows.len()).map(|i| self.satir_al(i).son).max().unwrap_or(0);
		// En az 10 dakika; 6 saatin üstü hata kaynaklı zamandır.
		let sure = (video.max(altyazi) + 60_000).clamp(600_000, 21_600_000);
		let yol = std::path::Path::new(&alt_onbellek_ana()).join(if gurultu { "gurultu.wav" } else { "sessiz.wav" });
		let boy = (sure * i64::from(HIZ) / 1000 * 2) as u32;
		let mut wav = Vec::with_capacity(boy as usize + 44);
		wav.extend(b"RIFF");
		wav.extend((boy + 36).to_le_bytes());
		wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
		wav.extend(HIZ.to_le_bytes());
		wav.extend((HIZ * 2).to_le_bytes());
		wav.extend(b"\x02\0\x10\0data");
		wav.extend(boy.to_le_bytes());
		if gurultu {
			let mut durum = 0x2545_F491u32;
			while wav.len() < boy as usize + 44 {
				durum ^= durum << 13;
				durum ^= durum >> 17;
				durum ^= durum << 5;
				wav.extend(((durum as i16) / 8).to_le_bytes());
			}
		} else {
			wav.resize(boy as usize + 44, 0);
		}
		match std::fs::write(&yol, wav) {
			Ok(()) => self.ses_ac(&yol.to_string_lossy()),
			Err(hata) => self.note = format!("Boş ses oluşturulamadı: {hata}"),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tus_takimi_komutlari_tabloda_var() {
		let komutlar: Vec<_> = (0x0D..=0x69).filter_map(|tus| crate::medusa::komut(tus, true)).collect();
		assert_eq!(komutlar.len(), 11);
		for kimlik in komutlar { assert!(komut_bul(kimlik).is_some(), "{kimlik}"); }
		assert_eq!(crate::medusa::komut(0x0D, false), None, "ana klavyedeki Enter kipe girmez");
	}

	#[test]
	fn menu_adlari_ve_ayraclar_gecerli() {
		const MENULER: [&str; 9] = ["", "Dosya", "Düzenle", "Altyazı", "Zamanlama", "Video", "Ses", "Otomasyon", "Görünüm"];
		for komut in KOMUTLAR {
			let menu = komut.menu.split('|').next().unwrap();
			assert!(MENULER.contains(&menu) || menu == "Yardım", "{}", komut.kimlik);
		}
		for ayrac in AYRACLAR { assert!(KOMUTLAR.iter().any(|komut| komut.kimlik == *ayrac), "{ayrac}"); }
		assert_eq!(obekler(&[1, 2, 5]), [(1, 2), (5, 5)]);
	}
}
