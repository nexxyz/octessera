pub(crate) use platform_core::ScanDirection;

platform_core::wire_name_enum! {
    /// Whether a Link layer steps a scan line across its grid.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum ScanMode {
        None => "none",
        Scanning => "scanning",
    }
}

platform_core::wire_name_enum! {
    /// The scan line's orientation: it steps down the rows or across the columns.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum ScanAxis {
        Rows => "rows",
        Columns => "columns",
    }
}

platform_core::wire_name_enum! {
    /// Whether each lane of a scan plays every cell's own note (`poly`) or one note at a time, the
    /// next note-on replacing its last note and its note-off ending that note (`mono`).
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum ScanLanes {
        Poly => "poly",
        Mono => "mono",
    }
}

platform_core::wire_name_enum! {
    /// Whether the Link mapping runs on across a scan's sections (`continue`) or every section
    /// plays with the first one's (`repeat`).
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum ScanMapping {
        Continue => "continue",
        Repeat => "repeat",
    }
}

impl super::NativeLinkLayer {
    /// Whether the layer keeps its place in time: always, but for a scan with Change At at `step`,
    /// whose line may start and turn on any step.
    pub(super) fn keeps_time(&self) -> bool {
        self.scan_mode != ScanMode::Scanning || self.change_at != super::ChangeAt::Step
    }

    /// The tile whose mapping `tile` plays with under this Link's scan.
    pub(super) fn mapping_tile(&self, (x, y): (usize, usize)) -> (usize, usize) {
        if self.scan_mode != ScanMode::Scanning {
            return (x, y);
        }
        let strategy = scan_line_strategy(
            self.scan_axis,
            self.scan_direction,
            self.scan_sections,
            self.scan_mapping,
        );
        platform_core::mapping_tile(super::GRID_WIDTH, super::GRID_HEIGHT, x, y, &strategy)
    }
}

/// The engine's scan line for a scanning Link: its axis, direction, sections (one is the whole
/// grid) and whether each section repeats the first one's mapping.
pub(crate) fn scan_line_strategy(
    axis: ScanAxis,
    direction: ScanDirection,
    sections: u8,
    mapping: ScanMapping,
) -> platform_core::TickStrategy {
    let sections = (sections > 1).then_some(usize::from(sections));
    let repeat_mapping = mapping == ScanMapping::Repeat;
    match axis {
        ScanAxis::Columns => platform_core::TickStrategy::ScanColumnActive {
            sections,
            direction,
            repeat_mapping,
        },
        ScanAxis::Rows => platform_core::TickStrategy::ScanRowActive {
            sections,
            direction,
            repeat_mapping,
        },
    }
}
