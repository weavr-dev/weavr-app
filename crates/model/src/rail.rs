//! The bar beside a terminal: where the thumb stands for a place in the history, and back.
//! Heights are in pixels from the upper end of the rail.

/// However long the history is, the thumb can be taken hold of.
pub const LEAST_THUMB: f32 = 24.;

/// What a thumb goes along. The upper end is the oldest row, the lower one the newest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rail {
    pub high: f32,
    /// Rows in sight at once.
    pub page: usize,
    /// Rows of the history above them, while the newest are in sight.
    pub above: usize,
}

impl Rail {
    /// How high the thumb is.
    pub fn thumb(&self) -> f32 {
        let share = self.page as f32 / (self.page + self.above).max(1) as f32;
        (self.high * share).max(LEAST_THUMB).min(self.high)
    }

    /// How far the thumb can go.
    fn way(&self) -> f32 {
        self.high - self.thumb()
    }

    /// Where a row lies, 0 being the oldest. The rows in sight always lie beside the thumb, also
    /// where it is higher than its share.
    pub fn height_of(&self, row: usize) -> f32 {
        let before = self.way() * (row.min(self.above) as f32 / self.above.max(1) as f32);
        let within = self.thumb() * (row.saturating_sub(self.above) as f32 / self.page.max(1) as f32);
        before + within
    }

    /// The upper end of the thumb while the view is this many rows up.
    pub fn top(&self, up: usize) -> f32 {
        self.height_of(self.above.saturating_sub(up))
    }

    /// How many rows the view is up when the upper end of the thumb is here.
    pub fn up_at(&self, top: f32) -> usize {
        if self.way() <= 0. {
            return 0;
        }
        let share = (top / self.way()).clamp(0., 1.);
        self.above - (share * self.above as f32).round() as usize
    }
}

/// A thumb in somebody's hand. It goes along the rail as it was when it was taken: rows that come
/// in the meantime neither move it nor change what lies under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    rail: Rail,
    /// From the pointer to the lower end of the thumb: that end stays when the thumb gets smaller.
    below: f32,
    /// Where it stands on its rail, in rows up.
    stands: usize,
    /// Where the view was seen last, and how many rows had come by then.
    up: usize,
    came: usize,
}

impl Held {
    /// Taken at this height, with the view this many rows up.
    pub fn new(rail: Rail, up: usize, at: f32) -> Held {
        Held { rail, below: rail.top(up) + rail.thumb() - at, stands: up, up, came: 0 }
    }

    /// The rail it goes along.
    pub fn rail(&self) -> Rail {
        self.rail
    }

    /// Whether it goes with the newest rows: then its rail is always the one of now.
    pub fn follows(&self) -> bool {
        self.up == 0
    }

    /// The upper end of the thumb, and its height.
    pub fn thumb(&self) -> (f32, f32) {
        (self.rail.top(self.stands), self.rail.thumb())
    }

    /// How things are now. A view that is up stays on its text, so it is farther up by the rows
    /// that came; at the end it goes with them. `false`: something else moved it, let go.
    pub fn sees(&mut self, rail: Rail, up: usize) -> bool {
        if up < self.up {
            return false;
        }
        if self.up == 0 {
            (self.rail, self.stands, self.came) = (rail, up, 0);
        } else {
            self.came += up - self.up;
        }
        self.up = up;
        true
    }

    /// The pointer is here now: how far up the view has to be, if that is another place.
    pub fn pulled(&mut self, at: f32) -> Option<usize> {
        let to = self.rail.up_at(at + self.below - self.rail.thumb());
        if to == self.stands {
            return None;
        }
        self.stands = to;
        Some(if to == 0 { 0 } else { to + self.came })
    }

    /// Where the view is after that. It cannot be above the oldest row that is still there.
    pub fn put(&mut self, up: usize) {
        self.up = up;
    }
}
