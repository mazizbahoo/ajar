//! Moving through a grid made of sections. An index counts cells across all of them.

pub struct Grid {
    counts: Vec<usize>,
    columns: usize,
}
impl Grid {
    pub fn new(counts: impl IntoIterator<Item = usize>, columns: usize) -> Self {
        Self { counts: counts.into_iter().filter(|c| *c > 0).collect(), columns }
    }
    /// The section holding `i`, with its first index.
    fn section(&self, i: usize) -> Option<(usize, usize)> {
        let mut start = 0;
        for (s, count) in self.counts.iter().enumerate() {
            if i < start + count {
                return Some((s, start));
            }
            start += count;
        }
        None
    }
    /// The cell below, in the same column where that row is long enough.
    pub fn down(&self, from: usize) -> usize {
        let Some((s, start)) = self.section(from) else { return from };
        let (local, count) = (from - start, self.counts[s]);
        if local + self.columns < count {
            return from + self.columns;
        }
        // A shorter last row takes the highlight on its last cell before the next section does.
        if local / self.columns < (count - 1) / self.columns {
            return start + count - 1;
        }
        self.counts.get(s + 1).map_or(from, |next| start + count + (local % self.columns).min(next - 1))
    }
    pub fn up(&self, from: usize) -> usize {
        let Some((s, start)) = self.section(from) else { return from };
        let local = from - start;
        if local >= self.columns {
            return from - self.columns;
        }
        let Some(before) = s.checked_sub(1).map(|s| self.counts[s]) else { return from };
        let last_row = (before - 1) / self.columns * self.columns;
        start - before + (last_row + local % self.columns).min(before - 1)
    }
}
