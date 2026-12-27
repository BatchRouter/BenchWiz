//! Build the triangle stream once. A hit's primitive index selects three
//! matching vertex normals. The fourth component encodes a material ID.
use std::f32::consts::{PI, TAU};

type Point = [f32; 3];
type Surface = (Point, Point);

#[derive(Default)]
pub(super) struct Gallery {
    pub positions: Vec<Point>,
    pub normals: Vec<[f32; 4]>,
}

fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] + b[i])
}

fn scale(v: Point, size: f32) -> Point {
    v.map(|c| c * size)
}

fn cross([x, y, z]: Point, [a, b, c]: Point) -> Point {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}

fn unit(v: Point) -> Point {
    scale(v, v.iter().map(|x| x * x).sum::<f32>().sqrt().recip())
}

impl Gallery {
    fn quad(&mut self, material: u32, corners: [Surface; 4]) {
        for i in [0, 1, 2, 0, 2, 3] {
            let (position, [x, y, z]) = corners[i];
            self.positions.push(position);
            self.normals.push([x, y, z, material as f32]);
        }
    }

    fn block(&mut self, material: u32, center: Point, half: Point) {
        for axis in 0..3 {
            for side in [-1., 1.] {
                let mut n = [0.; 3];
                n[axis] = side;
                let corners = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[a, b]| {
                    let mut p = center;
                    p[axis] += side * half[axis];
                    for (index, sign) in [((axis + 1) % 3, a), ((axis + 2) % 3, b)] {
                        p[index] += half[index] * sign;
                    }
                    (p, n)
                });
                self.quad(material, corners);
            }
        }
    }

    /// Parallel rings follow a closed curve. Reuse the initial ring at the
    /// seam, so reflections cannot leak through a gap at the wrap point.
    fn tube(&mut self, material: u32, path: impl Fn(f32) -> Point, radius: f32, rings: usize) {
        let circle = |a| {
            let center = path(a);
            let tangent = unit(add(path(a + 0.0005), scale(path(a - 0.0005), -1.)));
            let right = unit(cross(tangent, [0., 0., 1.]));
            let up = cross(tangent, right);
            std::array::from_fn::<_, 32, _>(|j| {
                let (s, c) = (TAU * j as f32 / 32.).sin_cos();
                let normal = add(scale(right, c), scale(up, s));
                (add(center, scale(normal, radius)), normal)
            })
        };
        let first = circle(0.);
        let mut last = first;
        for i in 1..=rings {
            let next = if i == rings {
                first
            } else {
                circle(TAU * i as f32 / rings as f32)
            };
            for j in 0..32 {
                let k = (j + 1) % 32;
                self.quad(material, [last[j], next[j], next[k], last[k]]);
            }
            last = next;
        }
    }
}

pub(super) fn gallery() -> Gallery {
    let mut scene = Gallery::default();
    scene.block(0, [0., -0.12, 8.], [12., 0.12, 24.]);
    for sign in [-1., 1.] {
        for x in [2.78, 3.07, 4.75] {
            scene.block(2, [sign * x, 0.008, 8.], [0.028, 0.008, 24.]);
        }
        scene.block(4, [sign * 2.92, 0.014, 8.], [0.044, 0.014, 24.]);
        scene.block(1, [sign * 5.2, 0.28, 8.], [0.69, 0.28, 24.]);
        for i in -5..11 {
            let z = i as f32 * 3.;
            scene.block(1, [sign * 4.9, 4.1, z], [0.57, 4.1, 0.32]);
            scene.block(2, [sign * 4.36, 4.1, z], [0.09, 4.1, 0.35]);
            scene.block(5, [sign * 4.24, 4.2, z], [0.031, 3.42, 0.08]);
            scene.block(1, [sign * 4., 7.7, z], [2.38, 0.51, 0.34]);
            scene.block(6, [sign * 3.86, 7.11, z], [2.2, 0.1, 0.08]);
        }
    }

    for i in 0..9 {
        let z = 5.2 + 3. * i as f32;
        scene.tube(2, |a| [4.1 * a.cos(), 2.95 + 4.1 * a.sin(), z], 0.15, 128);
        scene.tube(
            if i % 2 == 0 { 4 } else { 5 },
            |a| [3.95 * a.cos(), 2.95 + 3.95 * a.sin(), z - 0.09],
            0.045,
            128,
        );
    }
    // A pair of independently wound metallic trefoils and luminous cores.
    for (z, material, phase) in [(4.6, 3, 0.), (12., 2, PI / 3.)] {
        scene.tube(
            material,
            |a| {
                let r = 1.37 + 0.54 * (3. * a).cos();
                [
                    r * (2. * a + phase).sin(),
                    2.43 + r * (2. * a + phase).cos(),
                    z + 0.68 * (3. * a).sin(),
                ]
            },
            0.32,
            448,
        );
        for (r, finish) in [(2.32, 2), (2.41, 5)] {
            scene.tube(
                finish,
                |a| [r * a.cos(), 2.43 + r * a.sin(), z + 1.],
                0.035,
                160,
            );
        }
    }
    scene
}

#[test]
fn prism_hit_streams_are_finite_and_aligned() {
    let scene = gallery();
    // The shader uses three consecutive storage entries for each primitive.
    // Preserve both its indexing contract and the benchmark's triangle count.
    assert_eq!(scene.positions.len(), 247_812 * 3);
    assert_eq!(scene.positions.len(), scene.normals.len());
    assert!(scene.positions.iter().flatten().all(|v| v.is_finite()));
    for triangle in scene.normals.as_chunks::<3>().0 {
        for &[x, y, z, material] in triangle {
            assert!((x * x + y * y + z * z - 1.).abs() < 0.0001);
            assert_eq!(material, triangle[0][3]);
        }
    }
}
