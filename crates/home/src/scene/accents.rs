//! A piece can have wooden feet, fabric upholstery and metal fittings.
//! Record whole triangle ranges while drawing. Keeping these tags out of the
//! vertex format also keeps imported projects at their original memory cost.
use super::*;
use std::ops::Range;

#[derive(Clone, Debug, Default)]
pub(super) enum Accents {
    #[default]
    Base,
    Ranges(Vec<(Range<usize>, Finish)>),
    Detail(Finish),
}

impl Builder<'_> {
    /// Fixed material details keep independent texture coordinates even when
    /// the user adjusts the repeat, tint or orientation of the main surface.
    pub fn detail(&mut self, finish: Finish, draw: impl FnOnce(&mut Self)) {
        let start = self.part.vertices.len();
        let base = std::mem::replace(&mut self.part.surface, Surface::new([255; 3], finish));
        draw(self);
        self.part.surface = base;
        let end = self.part.vertices.len();
        if start == end {
            return;
        }
        let span = (start..end, finish);
        match &mut self.part.accents {
            Accents::Base => self.part.accents = Accents::Ranges(vec![span]),
            Accents::Ranges(ranges) => {
                debug_assert!(ranges.last().is_none_or(|(r, _)| r.end <= start));
                ranges.push(span);
            }
            Accents::Detail(_) => unreachable!("mesh has already been separated"),
        }
    }
}

impl Part {
    /// Identifies a secondary batch, even when it shares the primary finish.
    pub fn detail_finish(&self) -> Option<Finish> {
        if let Accents::Detail(finish) = self.accents {
            Some(finish)
        } else {
            None
        }
    }

    /// Keep a stable order and a single batch per secondary material. Split
    /// after sizing so a leg and seat keep the same transform and object ID.
    pub(super) fn split_details(mut self) -> Vec<Self> {
        let Accents::Ranges(ranges) = std::mem::take(&mut self.accents) else {
            return vec![self];
        };
        let mut details: Vec<Part> = Vec::new();
        let mut kept = 0;
        let mut cursor = 0;
        for (span, finish) in ranges {
            let at = details
                .iter()
                .position(|p| p.detail_finish() == Some(finish))
                .unwrap_or_else(|| {
                    let paint = self.vertices[span.start].color;
                    let mut sub = Self::new(self.id, &Surface::new(paint, finish));
                    sub.role = self.role;
                    sub.accents = Accents::Detail(finish);
                    details.push(sub);
                    details.len() - 1
                });
            details[at]
                .vertices
                .extend_from_slice(&self.vertices[span.clone()]);
            self.vertices.copy_within(cursor..span.start, kept);
            kept += span.start - cursor;
            cursor = span.end;
        }
        self.vertices.copy_within(cursor.., kept);
        self.vertices.truncate(kept + self.vertices.len() - cursor);
        if !self.vertices.is_empty() {
            details.insert(0, self);
        }
        details
    }
}
