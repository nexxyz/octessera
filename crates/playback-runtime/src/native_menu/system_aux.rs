use super::binding_picker::parameter_picker_group;
use super::click_picker::{
    click_picker_group, click_picker_mut, show_click_behavior_actions, ClickPickerSlot,
};
use super::{group, NativeMenuConfig, NativeMenuItem};

const AUX_MAPPINGS_LABEL: &str = "Aux Mappings";

pub(super) fn aux_mappings_group(config: &NativeMenuConfig) -> NativeMenuItem {
    group(
        AUX_MAPPINGS_LABEL,
        (0..platform_core::AUX_ENCODER_COUNT)
            .map(|index| {
                let click = |shifted| ClickPickerSlot::Aux { index, shifted };
                let binding = config.aux_bindings.get(index).cloned().unwrap_or_default();
                let shift_binding = config
                    .shift_aux_bindings
                    .get(index)
                    .cloned()
                    .unwrap_or_default();
                group(
                    format!("Aux {}", index + 1),
                    vec![
                        parameter_picker_group(
                            "Turn",
                            format!("aux:{index}:turn"),
                            binding.turn.as_ref(),
                        ),
                        click_picker_group(click(false), binding.click.as_ref(), config),
                        parameter_picker_group(
                            "S+Turn",
                            format!("shiftAux:{index}:turn"),
                            shift_binding.turn.as_ref(),
                        ),
                        click_picker_group(click(true), shift_binding.click.as_ref(), config),
                    ],
                )
            })
            .collect(),
    )
}

/// Shows the active layer's behavior actions in every Aux Click and S+Click picker under Link's
/// `mappings`.
pub(super) fn show_aux_click_behavior_actions(
    mappings: &mut NativeMenuItem,
    layer_index: usize,
    items: &[NativeMenuItem],
) {
    let Some(aux_mappings) = mappings
        .children
        .iter_mut()
        .find(|item| item.label == AUX_MAPPINGS_LABEL)
    else {
        return;
    };
    for (index, aux) in aux_mappings.children.iter_mut().enumerate() {
        for shifted in [false, true] {
            let slot = ClickPickerSlot::Aux { index, shifted };
            if let Some(picker) = click_picker_mut(aux, slot) {
                show_click_behavior_actions(picker, slot, layer_index, items);
            }
        }
    }
}
