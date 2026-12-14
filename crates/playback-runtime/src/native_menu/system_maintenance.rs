use super::{action_item, group, NativeMenuAction, NativeMenuItem, PlatformAction};

pub(super) fn maintenance_group(device: bool) -> NativeMenuItem {
    let mut children = vec![updates_group(device)];
    if device {
        children.push(action_item(
            "Backup / Restore",
            "system.backupRestore",
            NativeMenuAction::PlatformEffect(PlatformAction::SystemBackupRestore),
        ));
    }
    children.extend([
        saved_copies_group(&[]),
        action_item(
            "Hardware Test",
            "system.hardwareTest",
            NativeMenuAction::PlatformEffect(PlatformAction::SystemHardwareTest),
        ),
        reset_group(),
        action_item(
            "Sys. Info",
            "system.info",
            NativeMenuAction::PlatformEffect(PlatformAction::SystemInfo),
        ),
    ]);
    group("Maintenance", children)
}

pub(super) fn saved_copies_group(copies: &[(String, String)]) -> NativeMenuItem {
    let mut children: Vec<NativeMenuItem> = copies
        .iter()
        .map(|(id, label)| {
            action_item(
                label.clone(),
                format!("savedCopy.load.{id}"),
                NativeMenuAction::PlatformEffect(PlatformAction::SavedCopyLoad(id.clone())),
            )
        })
        .collect();
    children.push(action_item(
        "Refresh List",
        "savedCopy.refresh",
        NativeMenuAction::PlatformEffect(PlatformAction::SavedCopiesRefresh),
    ));
    group("Saved Copies", children)
}

fn updates_group(device: bool) -> NativeMenuItem {
    let mut children = vec![action_item(
        "Check",
        "system.updateCheck",
        NativeMenuAction::PlatformEffect(PlatformAction::SystemUpdateCheck),
    )];
    if device {
        children.extend([
            action_item(
                "Apply",
                "system.updateApply",
                NativeMenuAction::PlatformEffect(PlatformAction::SystemUpdateApply),
            ),
            action_item(
                "Rollback",
                "system.rollback",
                NativeMenuAction::PlatformEffect(PlatformAction::SystemRollback),
            ),
        ]);
    }
    group("Updates", children)
}

fn reset_group() -> NativeMenuItem {
    group(
        "Reset",
        vec![
            action_item(
                "Empty Patch",
                "system.clearAll",
                NativeMenuAction::PlatformEffect(PlatformAction::SystemClearAll),
            ),
            action_item(
                "Factory Patch",
                "factory.load",
                NativeMenuAction::PlatformEffect(PlatformAction::FactoryLoad),
            ),
            action_item(
                "Factory System",
                "system.factoryReset",
                NativeMenuAction::PlatformEffect(PlatformAction::SystemFactoryReset),
            ),
        ],
    )
}

pub(super) fn live_show_group() -> NativeMenuItem {
    group(
        "Live Show Mode",
        vec![
            action_item(
                "Start 48h",
                "maintenance.hold",
                NativeMenuAction::PlatformEffect(PlatformAction::MaintenanceHold),
            ),
            action_item(
                "End",
                "maintenance.release",
                NativeMenuAction::PlatformEffect(PlatformAction::MaintenanceRelease),
            ),
        ],
    )
}
