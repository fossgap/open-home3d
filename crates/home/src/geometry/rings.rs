//! Imported floor paths can draw inner loops by crossing a narrow bridge
//! twice. Split crossings, cancel repeated spans, then nest the remaining
//! simple contours. The editor never stores a self-intersecting floor.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub outer: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
}

pub(crate) fn separate(a: &[Point], b: &[Point]) -> bool {
    !edges(a).any(|(p, q)| {
        edges(b).any(|(u, v)| {
            if p.x.max(q.x) + JOIN < u.x.min(v.x)
                || u.x.max(v.x) + JOIN < p.x.min(q.x)
                || p.y.max(q.y) + JOIN < u.y.min(v.y)
                || u.y.max(v.y) + JOIN < p.y.min(q.y)
            {
                return false;
            }
            intersection(p, q, u, v)
                .is_some_and(|(s, t)| (0.0..=1.).contains(&s) && (0.0..=1.).contains(&t))
                || [(p, u, v), (q, u, v), (u, p, q), (v, p, q)]
                    .into_iter()
                    .any(|(p, a, b)| segment_projection(p, a, b).1 < JOIN)
        })
    })
}

pub(crate) fn disjoint(a: &[Point], b: &[Point]) -> bool {
    !inside(a[0], b) && !inside(b[0], a) && separate(a, b)
}

pub(crate) fn floor_regions(mut points: Vec<Point>) -> Result<Vec<Region>> {
    if points.len() > 4096 || !points.iter().copied().all(crate::valid) {
        return Err("Invalid or oversized floor outline".into());
    }
    points.dedup_by(|a, b| a.distance(*b) < JOIN);
    while points.len() > 1 && points[0].distance(*points.last().unwrap()) < JOIN {
        points.pop();
    }
    if simple_polygon(&points) {
        return Ok(vec![Region {
            outer: points,
            holes: vec![],
        }]);
    }
    let segs = edges(&points)
        .map(|(a, b)| Span {
            a,
            b,
            wall: 0,
            radius: 0.,
        })
        .collect();
    let graph = Network::from_segments(segs, true)?;
    let mut paths = graph.faces(|_, _, _| {});
    if paths.iter().map(|(ring, _)| ring.len()).sum::<usize>() > 8192 {
        return Err("Too many parts in the imported outline".into());
    }
    paths.sort_by(|(a, _), (b, _)| signed_area(b).total_cmp(&signed_area(a)));
    let mut result: Vec<Region> = Vec::new();
    for (ring, _) in paths {
        // The largest enclosing face has already been processed. A ring
        // inside a hole starts a separate island.
        if let Some(parent) = result
            .iter_mut()
            .rev()
            .find(|r| inside(ring[0], &r.outer) && !r.holes.iter().any(|h| inside(ring[0], h)))
        {
            if !separate(&ring, &parent.outer) || parent.holes.iter().any(|h| !separate(&ring, h)) {
                return Err("The inner edge touches another room outline.".into());
            }
            parent.holes.push(ring);
        } else {
            result.push(Region {
                outer: ring,
                holes: vec![],
            });
        }
    }
    Ok(result)
}

impl Room {
    pub fn contains(&self, p: Point) -> bool {
        inside(p, &self.points) && !self.voids.iter().any(|hole| inside(p, hole))
    }
    pub fn rings(&self) -> impl Iterator<Item = &[Point]> {
        std::iter::once(self.points.as_slice()).chain(self.voids.iter().map(Vec::as_slice))
    }
    pub fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.rings().flat_map(edges)
    }
    pub(crate) fn vertices_mut(&mut self) -> impl Iterator<Item = &mut Point> {
        self.points
            .iter_mut()
            .chain(self.voids.iter_mut().flatten())
    }
    pub(crate) fn vertex_count(&self) -> usize {
        self.rings().map(<[Point]>::len).sum()
    }
    pub fn accepts_void(&self, hole: &[Point]) -> bool {
        self.voids.len() < 256
            && self.vertex_count() + hole.len() <= 4096
            && simple_polygon(hole)
            && inside(hole[0], &self.points)
            && separate(hole, &self.points)
            && self.voids.iter().all(|other| disjoint(hole, other))
    }
    pub fn valid_shape(&self) -> bool {
        self.voids.len() <= 256
            && self.vertex_count() <= 4096
            && simple_polygon(&self.points)
            && self.voids.iter().enumerate().all(|(i, hole)| {
                simple_polygon(hole)
                    && inside(hole[0], &self.points)
                    && separate(hole, &self.points)
                    && self.voids[..i].iter().all(|other| {
                        !inside(hole[0], other) && !inside(other[0], hole) && separate(hole, other)
                    })
            })
    }
    /// Room fill for plan views and drawings. Inner loops are left transparent.
    pub fn triangles(&self) -> Result<(Vec<Point>, Vec<u32>)> {
        triangulate(&self.points, &self.voids)
    }
}
impl Region {
    pub fn triangles(&self) -> Result<(Vec<Point>, Vec<u32>)> {
        triangulate(&self.outer, &self.holes)
    }
    pub fn rings(&self) -> impl Iterator<Item = &[Point]> {
        std::iter::once(self.outer.as_slice()).chain(self.holes.iter().map(Vec::as_slice))
    }
    pub fn into_rings(self) -> Vec<Vec<Point>> {
        std::iter::once(self.outer).chain(self.holes).collect()
    }
    pub fn area(&self) -> f64 {
        (signed_area(&self.outer).abs()
            - self.holes.iter().map(|h| signed_area(h).abs()).sum::<f64>())
            * 1e-6
    }
}
fn triangulate(outline: &[Point], holes: &[Vec<Point>]) -> Result<(Vec<Point>, Vec<u32>)> {
    let mut points = outline.to_vec();
    let mut starts = Vec::with_capacity(holes.len());
    for ring in holes {
        starts.push(points.len());
        points.extend_from_slice(ring);
    }
    let flat: Vec<_> = points.iter().flat_map(|p| p.to_array()).collect();
    let result = earcutr::earcut(&flat, &starts, 2).map_err(crate::storage::err)?;
    Ok((points, result.into_iter().map(|i| i as u32).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn double_back_to_a_hole_and_retrace_a_partial_edge() {
        let path = vec![
            pt(0., 0.),
            pt(8000., 0.),
            pt(8000., 6000.),
            pt(5000., 6000.),
            pt(5000., 1500.),
            pt(1000., 1500.),
            pt(1000., 4500.),
            pt(5000., 4500.),
            pt(5000., 6000.),
            pt(0., 6000.),
        ];
        for v in [path.clone(), path.into_iter().rev().collect()] {
            let r = floor_regions(v).unwrap();
            assert_eq!(r.len(), 1);
            assert_eq!(r[0].holes.len(), 1);
            assert_eq!(signed_area(&r[0].outer), 48e6);
            assert_eq!(signed_area(&r[0].holes[0]), 12e6);
        }
    }
    #[test]
    fn repeated_corners_spurs_and_crossings_form_only_simple_faces() {
        let origin = Point::ZERO;
        let path = vec![
            origin,
            pt(3000., 0.),
            pt(3000., 2000.),
            pt(0., 2000.),
            origin,
            pt(-200., 0.),
            pt(0.13, 0.),
        ];
        let r = floor_regions(path).unwrap();
        assert_eq!(r.len(), 1);
        assert!(r[0].holes.is_empty());
        assert_eq!(signed_area(&r[0].outer), 6e6);
        let faces =
            floor_regions(vec![origin, pt(2000., 1000.), pt(0., 1000.), pt(2000., 0.)]).unwrap();
        assert_eq!(faces.len(), 2);
        assert_eq!(
            faces.iter().map(|r| signed_area(&r.outer)).sum::<f64>(),
            1e6
        );
    }
}
