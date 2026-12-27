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

pub(crate) fn solve_quad(
	quad: [Point; 4], base_size: Point, text_anchor: Point, screen_z: f64,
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
	let origin = (q0.0 + center * diagonal.0, q0.1 + center * diagonal.1);

	let depths = [1.0, z1, z1 + z3 - 1.0, z3];
	if depths.iter().any(|&depth| depth <= 1e-6) { return None; }
	let mut points = std::array::from_fn::<_, 4, _>(|index| {
		let (q, depth) = (quad[index], depths[index]);
		[(q.0 - origin.0) * depth, (q.1 - origin.1) * depth, screen_z * depth]
	});
	let [a, b, _, d] = points;
	let (u, v) = solve((b[0] - a[0], b[1] - a[1]), (d[0] - a[0], d[1] - a[1]), (-a[0], -a[1]))?;
	let depth = a[2] + u * (b[2] - a[2]) + v * (d[2] - a[2]);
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

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn projection_inverts_the_solver() {
		let quad = [(34.0, 28.0), (90.0, 35.0), (100.0, 66.0), (20.0, 60.0)];
		let (size, anchor) = ((80.0, 20.0), (0.5, 1.0));
		let tags = solve_quad(quad, size, anchor, 312.5).unwrap();
		for (a, b) in project(&tags, size, anchor, 312.5).unwrap().into_iter().zip(quad) {
			assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6, "{a:?} {b:?}");
		}
	}

	#[test]
	fn rectangle_and_trapezoid_yield_valid_ass_tags() {
		let rect = [(20.0, 30.0), (100.0, 30.0), (100.0, 50.0), (20.0, 50.0)];
		let flat = solve_quad(rect, (80.0, 20.0), (0.5, 1.0), 312.5).unwrap();
		assert_eq!(flat.scale, (1.0, 1.0));
		assert_eq!(flat.position, (60.0, 50.0));
		assert_eq!(flat.rotation, [0.0, 0.0, 0.0]);
		let projected = [(34.0, 30.0), (86.0, 30.0), (100.0, 60.0), (20.0, 60.0)];
		let tilt = solve_quad(projected, (80.0, 20.0), (0.5, 1.0), 312.5).unwrap();
		assert!(tilt.rotation[0].abs() > 10.0);
		assert!(tilt.rotation[1].abs() < 1e-9 && tilt.rotation[2].abs() < 1e-9);
		assert!(solve_quad([rect[0], rect[2], rect[1], rect[3]], (80.0, 20.0), (0.0, 0.0), 312.5).is_none());
	}
}
