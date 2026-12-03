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
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum ScanDirection {
        Forward => "forward",
        Reverse => "reverse",
    }
}

/// The engine's scan line for a scanning Link: its axis, direction, sections (one is the whole
/// grid) and whether the pitch restarts each section.
pub(crate) fn scan_line_strategy(
    axis: ScanAxis,
    direction: ScanDirection,
    sections: u8,
    restart_pitch: bool,
) -> platform_core::TickStrategy {
    let sections = (sections > 1).then_some(usize::from(sections));
    let reverse = direction == ScanDirection::Reverse;
    match axis {
        ScanAxis::Columns => platform_core::TickStrategy::ScanColumnActive {
            sections,
            reverse,
            restart_pitch,
        },
        ScanAxis::Rows => platform_core::TickStrategy::ScanRowActive {
            sections,
            reverse,
            restart_pitch,
        },
    }
}
