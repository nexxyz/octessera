//! What a behavior counts of its own steps, as the docs tell it: a loop's position, a pattern's
//! steps, the steps to the next page of a Sequencer, the steps of an Interval.

pub(super) type Page = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum World {
    Still,
    Keys,
    Loop {
        len: u64,
        at: u64,
    },
    Pattern {
        /// Which layout it plays, its Pattern row.
        number: u64,
        count: u64,
    },
    Interval {
        len: u64,
        count: u64,
    },
    /// What a listening behavior shows, told apart by how often it changed; it has no place to go to.
    Heard {
        changes: u64,
    },
    Pages(Pages),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pages {
    pub(super) advance: u64,
    pub(super) size: Page,
    /// The steps counted; the next one turns the page when it is a multiple of `advance`.
    pub(super) count: u64,
    /// The page that plays.
    pub(super) view: Page,
    /// The page a paused behavior shows until it goes on, where a new rate put it elsewhere.
    late: Option<Page>,
    /// Picked by hand since the last step: the next one plays it, a turn due there or not.
    picked: bool,
    /// The page the grid shows while Prepare is on.
    pub(super) seen: Option<Page>,
}

impl Pages {
    pub(super) fn new(size: Page, advance: u64, view: Page) -> Self {
        Self {
            advance,
            size,
            count: 0,
            view,
            late: None,
            picked: false,
            seen: None,
        }
    }

    fn page_after(&self, turns: u64) -> Page {
        let turns = turns as usize % (self.size.0 * self.size.1);
        (turns % self.size.0 + 1, turns / self.size.0 + 1)
    }

    fn step(&mut self) {
        let turns = self.advance > 0 && self.count > 0 && self.count.is_multiple_of(self.advance);
        if turns && !self.picked {
            let page = (self.view.1 - 1) * self.size.0 + self.view.0 - 1;
            self.view = self.page_after(page as u64 + 1);
        }
        (self.picked, self.late) = (false, None);
        self.count += 1;
    }

    fn stand(&mut self, step: u64) {
        self.count = step;
        if let Some(turns) = step.saturating_sub(1).checked_div(self.advance) {
            let shown = self.shown();
            self.view = self.page_after(turns);
            self.picked = false;
            self.late = Some(shown);
        }
    }

    pub(super) fn pick(&mut self, page: Page) {
        (self.view, self.picked, self.late) = (page, true, None);
    }

    /// The page the line reads.
    pub(super) fn shown(&self) -> Page {
        self.late.unwrap_or(self.view)
    }

    /// The page the next step shows and how far it is into it.
    fn comes_to(&self) -> (Page, u64) {
        let mut next = *self;
        next.step();
        (next.view, self.count % self.advance)
    }

    fn is_a_sequence(&self) -> bool {
        self.advance > 0 && self.size != (1, 1)
    }

    pub(super) fn fit(&self, page: Page) -> Page {
        (page.0.min(self.size.0), page.1.min(self.size.1))
    }
}

impl World {
    pub(super) fn step(&mut self) {
        match self {
            Self::Still | Self::Keys => {}
            Self::Loop { len, at } => *at = (*at + 1) % *len,
            Self::Pattern { count, .. } | Self::Interval { count, .. } => *count += 1,
            Self::Heard { changes } => *changes += 1,
            Self::Pages(pages) => pages.step(),
        }
    }

    /// Goes to where a world that ran up to step `step` plays it next.
    pub(super) fn stand(&mut self, step: u64) {
        match self {
            Self::Still | Self::Keys => {}
            Self::Loop { len, at } => *at = step % *len,
            Self::Pattern { count, .. } | Self::Interval { count, .. } => *count = step,
            Self::Heard { changes } => *changes += 1,
            Self::Pages(pages) => pages.stand(step),
        }
    }

    /// The first step, a Sequencer that turns its pages on the first one.
    pub(super) fn start(&mut self) {
        self.stand(0);
        self.run();
    }

    /// It is not paused: the page that plays shows.
    pub(super) fn run(&mut self) {
        if let Self::Pages(pages) = self {
            pages.late = None;
        }
    }

    /// Whether the world plays what one that plays step `step` next would.
    pub(super) fn stands_at(&self, step: u64) -> bool {
        let mut there = *self;
        there.stand(step);
        match (self, &there) {
            (Self::Heard { .. }, _) => true,
            (Self::Interval { len, count }, Self::Interval { count: other, .. }) => {
                *len == 0 || count % len == other % len
            }
            (Self::Pages(pages), Self::Pages(other)) => {
                !pages.is_a_sequence() || pages.comes_to() == other.comes_to()
            }
            _ => *self == there,
        }
    }

    pub(super) fn set(&mut self, key: &str, value: usize) {
        match (self, key) {
            (Self::Loop { len, at }, "lengthSteps") => {
                *len = value as u64;
                *at %= *len;
            }
            (Self::Interval { len, .. }, "autoDropInterval") => *len = value as u64,
            (Self::Pages(pages), "advanceSteps") => {
                pages.advance = value as u64;
                if value == 0 {
                    pages.view = pages.shown();
                }
            }
            (Self::Pages(pages), "pagesX" | "pagesY") => {
                match key {
                    "pagesX" => pages.size.0 = value,
                    _ => pages.size.1 = value,
                }
                pages.view = pages.fit(pages.view);
                pages.late = pages.late.map(|page| pages.fit(page));
                let several = pages.size != (1, 1);
                pages.seen = pages.seen.filter(|_| several).map(|seen| pages.fit(seen));
            }
            (Self::Pattern { number, .. }, "pattern") => *number = value as u64,
            (Self::Pattern { .. }, "cycleLength") => {}
            (world, _) => panic!("{world:?} has no {key}"),
        }
    }
}
