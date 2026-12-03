platform_core::wire_name_enum! {
    /// Which wins an Aux side that has both an Auto Map target and a manual binding.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub(crate) enum AuxPriority {
        #[default]
        Manual => "manual",
        Auto => "auto",
    }
}
