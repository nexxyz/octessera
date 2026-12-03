use super::native_impl::state_codec;
use crate::behavior::{BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

/// The rules of one behavior's world: how its state is built, saved, restored, stepped, touched,
/// drawn and offered as settings. A behavior registers its state type in `native_behavior.rs`.
pub(crate) trait BehaviorWorld: Sized + Serialize + DeserializeOwned {
    fn init(config: Value) -> Result<Self, String>;

    fn restore(data: Value) -> Result<Self, String> {
        state_codec::deserialize(data)
    }

    fn save(state: &Self) -> Result<Value, String> {
        state_codec::serialize(state)
    }

    fn on_input(state: Self, input: DeviceInput, context: &mut BehaviorContext) -> Self;

    fn on_tick(state: Self, context: &mut BehaviorContext) -> Self;

    fn render_model(state: &Self) -> BehaviorRenderModel;

    /// The behavior's settings rows. An empty list means the behavior has no Settings entry at
    /// all, so a behavior whose actions turn saved settings (`action_setting_keys`) must list rows.
    fn config_menu() -> Vec<BehaviorConfigItem> {
        Vec::new()
    }

    /// Restarts whatever the behavior counts in steps, on a transport restart.
    fn reset_transport_phase(_state: &mut Self) {}
}
