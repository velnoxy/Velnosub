//! MyThes (`th_*.dat`) eşanlamlılar sözlüğü; Aegisub'ın kullandığı biçim.

use std::collections::HashMap;

pub(crate) struct Sozluk {
	metin: String,
	/// Sözcük → anlam satırlarının başı ve sayısı.
	yerler: HashMap<String, (usize, usize)>,
}

fn coz(ham: &[u8]) -> Option<String> {
	let son = ham.iter().position(|&b| b == b'\n')?;
	let kodlama = String::from_utf8_lossy(&ham[..son]).trim().to_ascii_uppercase().replace('_', "-");
	let govde = &ham[son + 1..];
	if kodlama == "UTF-8" { return String::from_utf8(govde.to_vec()).ok(); }
	let turkce = matches!(kodlama.as_str(), "ISO8859-9" | "ISO-8859-9" | "WINDOWS-1254" | "CP1254");
	if !turkce && !matches!(kodlama.as_str(), "ISO8859-1" | "ISO-8859-1" | "WINDOWS-1252" | "ASCII") { return None; }
	Some(govde.iter().map(|&b| match b {
		0xD0 if turkce => 'Ğ', 0xDD if turkce => 'İ', 0xDE if turkce => 'Ş',
		0xF0 if turkce => 'ğ', 0xFD if turkce => 'ı', 0xFE if turkce => 'ş',
		_ => char::from(b),
	}).collect())
}

impl Sozluk {
	pub fn oku(ham: &[u8]) -> Result<Self, String> {
		let metin = coz(ham).ok_or("Sözlüğün kodlaması desteklenmiyor")?;
		let mut yerler = HashMap::new();
		let (mut konum, mut atla) = (0, 0);
		for satir in metin.split_inclusive('\n') {
			konum += satir.len();
			if atla > 0 { atla -= 1; continue; }
			let Some((sozcuk, adet)) = satir.trim_end().rsplit_once('|') else { continue };
			let Ok(adet) = adet.parse::<usize>() else { continue };
			yerler.insert(sozcuk.to_lowercase(), (konum, adet));
			atla = adet;
		}
		if yerler.is_empty() { return Err("Dosyada sözcük bulunamadı".into()); }
		Ok(Self { metin, yerler })
	}

	/// Her anlam için tür/başlık ve eşanlamlıları.
	pub fn bul(&self, sozcuk: &str) -> Vec<(&str, Vec<&str>)> {
		let Some(&(yer, adet)) = self.yerler.get(&sozcuk.to_lowercase()) else { return Vec::new() };
		self.metin[yer..].lines().take(adet).filter_map(|satir| {
			let (tur, kalan) = satir.trim_end().split_once('|')?;
			Some((tur, kalan.split('|').filter(|s| !s.is_empty()).collect()))
		}).collect()
	}
}

#[cfg(test)]
mod testler {
	use super::*;

	#[test]
	fn mythes_okunur() {
		let s = Sozluk::oku("UTF-8\ngüzel|2\n(sıfat)|hoş|şık\n-|iyi\nkötü|1\n-|fena\n".as_bytes()).unwrap();
		assert_eq!(s.bul("Güzel"), vec![("(sıfat)", vec!["hoş", "şık"]), ("-", vec!["iyi"])]);
		assert_eq!(s.bul("kötü").len(), 1);
		assert!(s.bul("yok").is_empty());
		assert_eq!(Sozluk::oku(b"ISO8859-9\nta\xfe|1\n-|kaya\n").unwrap().bul("taş")[0].1, ["kaya"]);
		assert!(Sozluk::oku(b"KOI8-R\na|1\n-|b\n").is_err());
	}
}
