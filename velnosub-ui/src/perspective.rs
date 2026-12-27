//! Recover ASS rotation, shear, scale and origin from a projected rectangle.
//! Uses the same screen distance and rotation order as Aegisub's
//! VisualToolPerspective::InnerToText.

type Point = (f64, f64);

pub(crate) struct Transform {
	pub origin: Point,
	pub position: Point,
	pub scale: Point,
	pub rotation: [f64; 3],
	pub shear: f64,
}

fn sub(a: Point, b: Point) -> Point {
	(a.0 - b.0, a.1 - b.1)
}

fn cross(a: Point, b: Point) -> f64 {
	a.0 * b.1 - a.1 * b.0
}

fn solve(a: Point, b: Point, target: Point) -> Option<Point> {
	let det = cross(a, b);
	(det.abs() > 1e-6).then(|| (cross(target, b) / det, cross(a, target) / det))
}

/// `\org` noktasının nasıl seçileceği (Aegisub `Org Mode`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Merkez {
	/// Dörtgenin köşegen kesişimi.
	Orta,
	/// `\fax` gerektirmeyen en yakın nokta.
	Faxsiz,
	/// Verilen nokta korunur.
	Koru(Point),
}

/// `\fax` 0 olsun diye merkezin konacağı yer. `t = q0 - org`, `a|t|² - b·t + c = 0`
/// çemberinde (ya da doğrusunda) aranır; `orta`ya en yakın çözüm seçilir.
fn faxsiz_merkez([q0, q1, _, q3]: [Point; 4], (z1, z3): Point, orta: Point, screen_z: f64) -> Point {
	let dot = |a: Point, b: Point| a.0 * b.0 + a.1 * b.1;
	let (v1, v3) = (sub(q1, q0), sub(q3, q0));
	let a = (1.0 - z1) * (1.0 - z3);
	let b = (z1 * v1.0 + z3 * v3.0 - z1 * z3 * (v1.0 + v3.0), z1 * v1.1 + z3 * v3.1 - z1 * z3 * (v1.1 + v3.1));
	let c = z1 * z3 * dot(v1, v3) + a * screen_z * screen_z;
	let t = sub(q0, orta);
	let t = if a.abs() < 1e-9 {
		let boy = dot(b, b);
		// Paralelkenarda merkezin yeri sonucu değiştirmez.
		if boy < 1e-9 { return orta; }
		let k = (c - dot(t, b)) / boy;
		(t.0 + b.0 * k, t.1 + b.1 * k)
	} else {
		let m = (b.0 / (2.0 * a), b.1 / (2.0 * a));
		let kare = dot(m, m) - c / a;
		if kare <= 0.0 { return orta; }
		let (d, yaricap) = (sub(t, m), kare.sqrt());
		let boy = d.0.hypot(d.1);
		if boy < 1e-9 { (m.0 + yaricap, m.1) } else { (m.0 + d.0 / boy * yaricap, m.1 + d.1 / boy * yaricap) }
	};
	sub(q0, t)
}

pub(crate) fn solve_quad(
	quad: [Point; 4], base_size: Point, text_anchor: Point, screen_z: f64, merkez: Merkez,
) -> Option<Transform> {
	let [q0, q1, q2, q3] = quad;
	if base_size.0 <= 0.0 || base_size.1 <= 0.0 || screen_z <= 0.0 { return None; }
	for index in 0..4 {
		let a = quad[index];
		let b = quad[(index + 1) % 4];
		let c = quad[(index + 2) % 4];
		if cross(sub(b, a), sub(c, b)) <= 1e-6 { return None; }
	}
	let (z1, z3) = solve(sub(q1, q2), sub(q3, q2), sub(q0, q2))?;
	let diagonal = sub(q2, q0);
	let (center, _) = solve(diagonal, sub(q1, q3), sub(q3, q0))?;
	let orta = (q0.0 + center * diagonal.0, q0.1 + center * diagonal.1);
	let origin = match merkez {
		Merkez::Orta => orta,
		Merkez::Faxsiz => faxsiz_merkez(quad, (z1, z3), orta, screen_z),
		Merkez::Koru(p) => p,
	};

	let depths = [1.0, z1, z1 + z3 - 1.0, z3];
	if depths.iter().any(|&depth| depth <= 1e-6) { return None; }
	let mut points = std::array::from_fn::<_, 4, _>(|index| {
		let (q, depth) = (quad[index], depths[index]);
		[(q.0 - origin.0) * depth, (q.1 - origin.1) * depth, screen_z * depth]
	});
	let [a, b, _, d] = points;
	let (u, v) = solve((b[0] - a[0], b[1] - a[1]), (d[0] - a[0], d[1] - a[1]), (-a[0], -a[1]))?;
	let depth = a[2] + u * (b[2] - a[2]) + v * (d[2] - a[2]);
	// Merkez düzlemin ufkunun ötesindeyse metin kameranın arkasında kalır.
	if depth <= 1e-6 * screen_z { return None; }
	for point in &mut points {
		for axis in point.iter_mut() { *axis *= screen_z / depth; }
		point[2] -= screen_z;
	}

	let [a, b, _, d] = points;
	let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
	let ad = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
	let normal = [ab[1] * ad[2] - ab[2] * ad[1], ab[2] * ad[0] - ab[0] * ad[2], ab[0] * ad[1] - ab[1] * ad[0]];
	let y = normal[0].atan2(normal[2]);
	let (sy, cy) = y.sin_cos();
	let x = normal[1].atan2(normal[0] * sy + normal[2] * cy);
	let (sx, cx) = x.sin_cos();
	let flatten = |[a, b, c]: [f64; 3]| (a * cy - c * sy, b * cx - (a * sy + c * cy) * sx);
	let ab = flatten(ab);
	let z = ab.1.atan2(ab.0);
	let (sz, cz) = z.sin_cos();
	let unrotate = |p: [f64; 3]| {
		let (x, y) = flatten(p);
		(x * cz + y * sz, -x * sz + y * cz)
	};
	let top = unrotate(a);
	let side = unrotate(ad);
	let width = ab.0.hypot(ab.1);
	let height = side.1;
	if height < 1e-6 || width < 1e-6 { return None; }

	let scale = (width / base_size.0, height / base_size.1);
	let shear = side.0 / height * scale.1 / scale.0;
	let position = (
		origin.0 + top.0 + width * text_anchor.0,
		origin.1 + top.1 + height * text_anchor.1,
	);
	let rotation = [x.to_degrees(), -y.to_degrees(), -z.to_degrees()];
	let values = [origin.0, origin.1, position.0, position.1, scale.0, scale.1, shear];
	values.into_iter().chain(rotation).all(f64::is_finite)
		.then_some(Transform { origin, position, scale, rotation, shear })
}

/// `solve_quad`ın tersi: etiketlerin ekranda verdiği dört köşe.
/// Köşelerden biri kameranın arkasına düşerse `None`.
pub(crate) fn project(t: &Transform, base_size: Point, text_anchor: Point, screen_z: f64) -> Option<[Point; 4]> {
	let (width, height) = (base_size.0 * t.scale.0, base_size.1 * t.scale.1);
	let top = (t.position.0 - t.origin.0 - width * text_anchor.0, t.position.1 - t.origin.1 - height * text_anchor.1);
	let side = t.shear * height * t.scale.0 / t.scale.1;
	let [x, y, z] = [t.rotation[0], -t.rotation[1], -t.rotation[2]].map(f64::to_radians);
	let ((sx, cx), (sy, cy), (sz, cz)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
	let mut quad = [(0.0, 0.0); 4];
	for (corner, (u, v)) in quad.iter_mut().zip([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]) {
		let p = (top.0 + u * width + v * side, top.1 + v * height);
		let (px, py) = (p.0 * cz - p.1 * sz, p.0 * sz + p.1 * cz);
		let (b, w) = (py * cx, -py * sx);
		let (a, c) = (px * cy + w * sy, w * cy - px * sy);
		let depth = (screen_z + c) / screen_z;
		if depth <= 1e-3 { return None; }
		*corner = (t.origin.0 + a / depth, t.origin.1 + b / depth);
	}
	quad.iter().all(|p| p.0.is_finite() && p.1.is_finite()).then_some(quad)
}

/// Birim kareyi dörtgene taşıyan izdüşüm matrisi (köşe sırası `quad` ile aynı).
pub(crate) struct Izdusum([[f64; 3]; 3]);

impl Izdusum {
	pub(crate) fn yeni([q0, q1, q2, q3]: [Point; 4]) -> Option<Self> {
		let s = (q0.0 - q1.0 + q2.0 - q3.0, q0.1 - q1.1 + q2.1 - q3.1);
		let (g, h) = solve(sub(q1, q2), sub(q3, q2), s)?;
		Some(Self([
			[q1.0 - q0.0 + g * q1.0, q3.0 - q0.0 + h * q3.0, q0.0],
			[q1.1 - q0.1 + g * q1.1, q3.1 - q0.1 + h * q3.1, q0.1],
			[g, h, 1.0],
		]))
	}

	/// Düzlem → ekran; ufka çok yakın ya da ötesindeki nokta `None`.
	pub(crate) fn ekrana(&self, (u, v): Point) -> Option<Point> {
		let [x, y, w] = self.0.map(|s| s[0] * u + s[1] * v + s[2]);
		(w > 0.02).then(|| (x / w, y / w))
	}

	/// Ekran → düzlem.
	pub(crate) fn duzleme(&self, (x, y): Point) -> Option<Point> {
		let [[a, b, c], [d, e, f], [g, h, i]] = self.0;
		let w = (d * h - e * g) * x + (b * g - a * h) * y + (a * e - b * d);
		let u = (e * i - f * h) * x + (c * h - b * i) * y + (b * f - c * e);
		let v = (f * g - d * i) * x + (a * i - c * g) * y + (c * d - a * f);
		let p = (u / w, v / w);
		(p.0.is_finite() && p.1.is_finite()).then_some(p)
	}

	fn kutu(&self, [a, b]: [Point; 2]) -> Option<[Point; 4]> {
		Some([self.ekrana(a)?, self.ekrana((b.0, a.1))?, self.ekrana(b)?, self.ekrana((a.0, b.1))?])
	}
}

/// Metnin dörtgeni ile onu çevreleyen düzlemin ilişkisi.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Sekil {
	pub ic: [Point; 4],
	/// Metnin, dış dörtgenin birim karesindeki sol üst ve sağ alt köşesi.
	pub c: [Point; 2],
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Tut { Ic(usize), Dis(usize), Orta, Merkez }

#[derive(Clone, Copy, Default)]
pub(crate) struct Tuslar { pub shift: bool, pub ctrl: bool, pub alt: bool }

fn disbukey(q: [Point; 4]) -> bool {
	(0..4).all(|i| cross(sub(q[(i + 1) % 4], q[i]), sub(q[(i + 2) % 4], q[(i + 1) % 4])) > 1e-6)
}

/// `d`nin iki yönden kendisine yakın olanındaki izi.
fn eksene_indir(d: Point, yonler: [Point; 2]) -> Point {
	let [a, b] = yonler.map(|y| {
		let k = (d.0 * y.0 + d.1 * y.1) / (y.0 * y.0 + y.1 * y.1).max(1e-12);
		(y.0 * k, y.1 * k)
	});
	let uzak = |p: Point| (p.0 - d.0).hypot(p.1 - d.1);
	if uzak(a) <= uzak(b) { a } else { b }
}

/// `eski` kutunun `i` köşesi `p`ye gelince; karşı kenarlar yerinde kalır.
fn kose_koy([a, b]: [Point; 2], i: usize, p: Point) -> [Point; 2] {
	let (sol, ust) = (i == 0 || i == 3, i < 2);
	[(if sol { p.0 } else { a.0 }, if ust { p.1 } else { a.1 }), (if sol { b.0 } else { p.0 }, if ust { b.1 } else { p.1 })]
}

/// Kutunun tersi: birim karenin, `c` kutusunun kendi düzlemindeki köşeleri.
fn ters_kutu([a, b]: [Point; 2]) -> Option<[Point; 2]> {
	let (g, y) = (b.0 - a.0, b.1 - a.1);
	(g > 1e-6 && y > 1e-6).then(|| [(-a.0 / g, -a.1 / y), ((1.0 - a.0) / g, (1.0 - a.1) / y)])
}

pub(crate) fn orta_nokta(q: [Point; 4]) -> Option<Point> { Izdusum::yeni(q)?.ekrana((0.5, 0.5)) }

impl Sekil {
	pub(crate) const PAY: [Point; 2] = [(0.25, 0.25), (0.75, 0.75)];

	/// Kayıtlı dış dörtgen verilirse metnin ondaki yeri okunur; yoksa olağan pay bırakılır.
	pub(crate) fn yeni(ic: [Point; 4], dis: Option<[Point; 4]>) -> Self {
		let kayitli = dis.and_then(|dis| {
			let d = Izdusum::yeni(dis)?;
			let sekil = Self { ic, c: [d.duzleme(ic[0])?, d.duzleme(ic[2])?] };
			sekil.dis().map(|_| sekil)
		});
		// Dik bakışta olağan pay ufku aşabilir; sığana kadar daraltılır.
		kayitli.or_else(|| (2..12).map(|k| 0.5f64.powi(k)).map(|m| Self { ic, c: [(m, m), (1.0 - m, 1.0 - m)] })
			.find(|sekil| sekil.dis().is_some())).unwrap_or(Self { ic, c: Self::PAY })
	}

	pub(crate) fn dis(&self) -> Option<[Point; 4]> {
		Izdusum::yeni(self.ic)?.kutu(ters_kutu(self.c)?).filter(|q| disbukey(*q))
	}

	pub(crate) fn tutamac(&self, tut: Tut, org: Point) -> Option<Point> {
		match tut {
			Tut::Ic(i) => Some(self.ic[i]),
			Tut::Dis(i) => self.dis().map(|q| q[i]),
			Tut::Orta => orta_nokta(self.ic),
			Tut::Merkez => Some(org),
		}
	}

	/// Tutamacı başlangıç durumundan `d` kadar sürükler. `kilit`: `None` dış
	/// dörtgen kapalı, `Some(true)` kilitli. Geçersiz sonuç `None`.
	/// Shift düzlemin eksenlerine, Ctrl ortaya göre bakışıklığa, Ctrl+Alt köşegenlere
	/// (Shift ile köşelere) uyar.
	pub(crate) fn surukle(&self, tut: Tut, d: Point, kilit: Option<bool>, tus: Tuslar) -> Option<Self> {
		let bas = self.tutamac(tut, (0.0, 0.0))?;
		let serbest = kilit == Some(false);
		let d = if !tus.shift || (tus.ctrl && tus.alt) { d }
			else if tut == Tut::Orta && !serbest { eksene_indir(d, [(1.0, 0.0), (0.0, 1.0)]) }
			else {
				let ic = Izdusum::yeni(self.ic)?;
				let uv = ic.duzleme(bas)?;
				// Yön için küçük adım yeter; tam birim ufku aşabilir.
				let (x, y) = (ic.ekrana((uv.0 + 0.01, uv.1))?, ic.ekrana((uv.0, uv.1 + 0.01))?);
				eksene_indir(d, [sub(x, bas), sub(y, bas)])
			};
		let mut p = (bas.0 + d.0, bas.1 + d.1);
		let mut yeni = *self;
		let (dortgen, i, icte) = match tut {
			Tut::Merkez => return Some(yeni),
			Tut::Orta if serbest => {
				let dis = Izdusum::yeni(self.dis()?)?;
				let (a, b) = (dis.duzleme(bas)?, dis.duzleme(p)?);
				yeni.c = self.c.map(|c| (c.0 + b.0 - a.0, c.1 + b.1 - a.1));
				yeni.ic = dis.kutu(yeni.c)?;
				return disbukey(yeni.ic).then_some(yeni);
			}
			Tut::Orta => {
				yeni.ic = self.ic.map(|q| (q.0 + d.0, q.1 + d.1));
				return Some(yeni);
			}
			Tut::Ic(i) => (self.ic, i, true),
			Tut::Dis(i) => (self.dis()?, i, false),
		};
		let eski = Izdusum::yeni(dortgen)?;
		let degisen = if tus.ctrl {
			let orta = eski.ekrana((0.5, 0.5))?;
			if tus.alt && tus.shift {
				let uzak = |q: &Point| (q.0 - p.0).hypot(q.1 - p.1);
				p = *dortgen.iter().min_by(|a, b| uzak(a).total_cmp(&uzak(b)))?;
			} else if tus.alt {
				let iz = eksene_indir(sub(p, orta), [sub(dortgen[0], orta), sub(dortgen[1], orta)]);
				p = (orta.0 + iz.0, orta.1 + iz.1);
			}
			let uv = eski.duzleme(p)?;
			let isaret = |k: usize| (if k == 1 || k == 2 { -1.0 } else { 1.0 }, if k >= 2 { -1.0 } else { 1.0 });
			let mut q = dortgen;
			for (j, kose) in q.iter_mut().enumerate() {
				let (a, b) = (isaret(i), isaret(j));
				*kose = eski.ekrana((0.5 + (uv.0 - 0.5) * a.0 * b.0, 0.5 + (uv.1 - 0.5) * a.1 * b.1))?;
			}
			q
		} else {
			let mut q = dortgen;
			q[i] = p;
			q
		};
		match (icte, kilit) {
			(true, Some(false)) => {
				// Düzlem sabit: metin yalnız içinde boyutlanır.
				let dis = Izdusum::yeni(self.dis()?)?;
				yeni.c = if tus.ctrl { [dis.duzleme(degisen[0])?, dis.duzleme(degisen[2])?] } else { kose_koy(self.c, i, dis.duzleme(p)?) };
				yeni.ic = dis.kutu(yeni.c)?;
			}
			(true, _) => yeni.ic = degisen,
			(false, Some(true)) => {
				let ic = Izdusum::yeni(self.ic)?;
				let d = if tus.ctrl { [ic.duzleme(degisen[0])?, ic.duzleme(degisen[2])?] }
					else { kose_koy(ters_kutu(self.c)?, i, ic.duzleme(p)?) };
				yeni.c = ters_kutu(d)?;
			}
			(false, _) => yeni.ic = Izdusum::yeni(degisen).filter(|_| disbukey(degisen))?.kutu(self.c)?,
		}
		(disbukey(yeni.ic) && (kilit.is_none() || yeni.dis().is_some())).then_some(yeni)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const EGIK: [Point; 4] = [(34.0, 28.0), (90.0, 35.0), (100.0, 66.0), (20.0, 60.0)];

	fn yakin(a: Point, b: Point) -> bool { (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6 }

	#[test]
	fn merkez_kipleri_ayni_dortgeni_verir() {
		let (size, anchor) = ((80.0, 20.0), (0.5, 1.0));
		let coz = |merkez| {
			let t = solve_quad(EGIK, size, anchor, 312.5, merkez).unwrap();
			for (a, b) in project(&t, size, anchor, 312.5).unwrap().into_iter().zip(EGIK) { assert!(yakin(a, b), "{merkez:?} {a:?} {b:?}"); }
			t
		};
		assert!(coz(Merkez::Orta).shear.abs() > 1e-3);
		assert!(coz(Merkez::Faxsiz).shear.abs() < 1e-6);
		assert_eq!(coz(Merkez::Koru((50.0, 40.0))).origin, (50.0, 40.0));
	}

	#[test]
	fn izdusum_gidis_donus() {
		let d = Izdusum::yeni(EGIK).unwrap();
		for (uv, q) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].into_iter().zip(EGIK) {
			assert!(yakin(d.ekrana(uv).unwrap(), q));
		}
		assert!(yakin(d.duzleme(d.ekrana((0.3, 0.8)).unwrap()).unwrap(), (0.3, 0.8)));
	}

	#[test]
	fn kilitsiz_dis_duzlemi_metin_degistirmez() {
		let sekil = Sekil::yeni(EGIK, None);
		let dis = sekil.dis().unwrap();
		let tus = Tuslar::default();
		// Kilitsiz: iç köşe ve orta sürüklenince düzlem yerinde kalır.
		for tut in [Tut::Ic(2), Tut::Orta] {
			let yeni = sekil.surukle(tut, (4.0, 3.0), Some(false), tus).unwrap();
			assert_ne!(yeni.ic, sekil.ic);
			for (a, b) in yeni.dis().unwrap().into_iter().zip(dis) { assert!(yakin(a, b), "{tut:?} {a:?} {b:?}"); }
		}
		// Kilitsiz dış köşe metni de eğer; kilitliyken metne dokunmaz.
		let yeni = sekil.surukle(Tut::Dis(0), (-3.0, -2.0), Some(false), tus).unwrap();
		assert!(yakin(yeni.dis().unwrap()[0], (dis[0].0 - 3.0, dis[0].1 - 2.0)) && yakin(yeni.dis().unwrap()[2], dis[2]));
		assert_ne!(yeni.ic, sekil.ic);
		let yeni = sekil.surukle(Tut::Dis(0), (-3.0, -2.0), Some(true), tus).unwrap();
		assert_eq!(yeni.ic, sekil.ic);
		assert!(yakin(yeni.dis().unwrap()[0], (dis[0].0 - 3.0, dis[0].1 - 2.0)) && yakin(yeni.dis().unwrap()[2], dis[2]));
		// Kayıtlı dörtgenden aynı ilişki geri okunur.
		let okunan = Sekil::yeni(EGIK, Some(dis));
		assert!(yakin(okunan.c[0], sekil.c[0]) && yakin(okunan.c[1], sekil.c[1]));
	}

	#[test]
	fn dik_bakista_duzlem_daraltilir() {
		let dik = [(155.0, 316.0), (455.0, 268.0), (455.0, 384.0), (155.0, 334.0)];
		assert!(Sekil { ic: dik, c: Sekil::PAY }.dis().is_none());
		assert!(Sekil::yeni(dik, None).dis().is_some());
	}

	#[test]
	fn degistirici_tuslar() {
		let kare = [(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (0.0, 50.0)];
		let sekil = Sekil::yeni(kare, None);
		let cek = |tus| sekil.surukle(Tut::Ic(0), (-10.0, -4.0), None, tus).unwrap().ic;
		assert_eq!(cek(Tuslar::default())[0], (-10.0, -4.0));
		assert!(yakin(cek(Tuslar { shift: true, ..Default::default() })[0], (-10.0, 0.0)));
		let bakisik = cek(Tuslar { ctrl: true, ..Default::default() });
		assert!(yakin(bakisik[0], (-10.0, -4.0)) && yakin(bakisik[2], (110.0, 54.0)));
		// İçbükey ve ters dönmüş dörtgen kabul edilmez.
		assert!(sekil.surukle(Tut::Ic(0), (90.0, 45.0), None, Tuslar::default()).is_none());
	}

	#[test]
	fn projection_inverts_the_solver() {
		let quad = [(34.0, 28.0), (90.0, 35.0), (100.0, 66.0), (20.0, 60.0)];
		let (size, anchor) = ((80.0, 20.0), (0.5, 1.0));
		let tags = solve_quad(quad, size, anchor, 312.5, Merkez::Orta).unwrap();
		for (a, b) in project(&tags, size, anchor, 312.5).unwrap().into_iter().zip(quad) {
			assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6, "{a:?} {b:?}");
		}
	}

	#[test]
	fn rectangle_and_trapezoid_yield_valid_ass_tags() {
		let rect = [(20.0, 30.0), (100.0, 30.0), (100.0, 50.0), (20.0, 50.0)];
		let flat = solve_quad(rect, (80.0, 20.0), (0.5, 1.0), 312.5, Merkez::Orta).unwrap();
		assert_eq!(flat.scale, (1.0, 1.0));
		assert_eq!(flat.position, (60.0, 50.0));
		assert_eq!(flat.rotation, [0.0, 0.0, 0.0]);
		let projected = [(34.0, 30.0), (86.0, 30.0), (100.0, 60.0), (20.0, 60.0)];
		let tilt = solve_quad(projected, (80.0, 20.0), (0.5, 1.0), 312.5, Merkez::Orta).unwrap();
		assert!(tilt.rotation[0].abs() > 10.0);
		assert!(tilt.rotation[1].abs() < 1e-9 && tilt.rotation[2].abs() < 1e-9);
		assert!(solve_quad([rect[0], rect[2], rect[1], rect[3]], (80.0, 20.0), (0.0, 0.0), 312.5, Merkez::Orta).is_none());
	}
}
