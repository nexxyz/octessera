//! What a behavior counts of its layer's steps, as the docs tell it: a loop's position, a pattern's
//! steps, the steps to the next page of a Sequencer, the steps of an Interval.

type Page = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum World {
    Still,
    Keys,
    Loop { len: u64, at: u64 },
    Pattern { count: u64 },
    Interval { len: u64, count: u64 },
    Pages(Pages),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pages {
    pub(super) advance: u64,
    pub(super) size: Page,
    /// The steps counted; the next one turns the page when it is a multiple of `advance`.
    pub(super) count: u64,
    /// The page the turns have come to, and the one in view, which stays behind while frozen.
    pub(super) due: Page,
    pub(super) view: Page,
}

impl Pages {
    fn page_after(&self, turns: u64) -> Page {
        let turns = turns as usize % (self.size.0 * self.size.1);
        (turns % self.size.0 + 1, turns / self.size.0 + 1)
    }

    fn turns_to(&self, page: Page) -> u64 {
        ((page.1 - 1) * self.size.0 + page.0 - 1) as u64
    }

    fn turns_next(&self) -> bool {
        self.advance > 0 && self.count > 0 && self.count.is_multiple_of(self.advance)
    }

    fn count_step(&mut self) {
        if self.turns_next() {
            self.due = self.page_after(self.turns_to(self.due) + 1);
        }
        self.count += 1;
    }

    fn stand(&mut self, step: u64) {
        self.count = step;
        if let Some(turns) = step.saturating_sub(1).checked_div(self.advance) {
            self.due = self.page_after(turns);
        }
    }

    /// The page the next step shows and how far it is into it.
    fn comes_to(&self) -> (Page, u64) {
        let mut next = *self;
        next.count_step();
        (next.due, self.count % self.advance)
    }

    fn is_a_sequence(&self) -> bool {
        self.advance > 0 && self.size != (1, 1)
    }

    fn fit(&self, page: Page) -> Page {
        (page.0.min(self.size.0), page.1.min(self.size.1))
    }
}

impl World {
    /// Counts a step the world plays.
    pub(super) fn step(&mut self) {
        self.pass();
        if let Self::Pages(pages) = self {
            pages.view = pages.due;
        }
    }

    /// Counts a step for which the world stands still.
    pub(super) fn pass(&mut self) {
        match self {
            Self::Still | Self::Keys => {}
            Self::Loop { len, at } => *at = (*at + 1) % *len,
            Self::Pattern { count } | Self::Interval { count, .. } => *count += 1,
            Self::Pages(pages) => pages.count_step(),
        }
    }

    /// Goes to where a world that ran up to step `step` plays it next.
    pub(super) fn stand(&mut self, step: u64) {
        match self {
            Self::Still | Self::Keys => {}
            Self::Loop { len, at } => *at = step % *len,
            Self::Pattern { count } | Self::Interval { count, .. } => *count = step,
            Self::Pages(pages) => pages.stand(step),
        }
    }

    /// Play and Launch Layer: the first step, a Sequencer that turns its pages on the first one.
    pub(super) fn start(&mut self) {
        self.stand(0);
        if let Self::Pages(pages) = self {
            pages.view = if pages.advance > 0 {
                (1, 1)
            } else {
                pages.view
            };
            pages.due = pages.view;
        }
    }

    /// Whether the world plays what one that plays step `step` next would.
    pub(super) fn stands_at(&self, step: u64) -> bool {
        let mut there = *self;
        there.stand(step);
        match (self, &there) {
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
                    pages.due = pages.view;
                }
            }
            (Self::Pages(pages), "pagesX" | "pagesY") => {
                match key {
                    "pagesX" => pages.size.0 = value,
                    _ => pages.size.1 = value,
                }
                pages.view = pages.fit(pages.view);
                pages.due = pages.fit(pages.due);
            }
            (Self::Pages(pages), "pageX" | "pageY") => {
                let picked = match key {
                    "pageX" => (value, pages.view.1),
                    _ => (pages.view.0, value),
                };
                if picked != pages.view {
                    pages.view = pages.fit(picked);
                    pages.due = pages.view;
                }
            }
            (Self::Pattern { .. }, "cycleLength" | "pattern") => {}
            (world, _) => panic!("{world:?} has no {key}"),
        }
    }
}
