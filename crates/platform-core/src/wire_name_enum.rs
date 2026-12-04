/// Declares a fieldless enum whose variants are saved and sent as fixed wire names, each written
/// `Variant => "wire_name"`. The enum gets `ALL` in declaration order, `wire_name`,
/// `from_wire_name` (exact, case-sensitive) and a `Serialize` that writes the wire name.
/// Callers depend on `serde` themselves; the generated impl names `::serde`.
#[macro_export]
macro_rules! wire_name_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $($(#[$variant_meta:meta])* $variant:ident => $wire:literal,)+
        }
    ) => {
        $(#[$meta])*
        $vis enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            $vis const ALL: [Self; [$($wire),+].len()] = [$(Self::$variant),+];

            $vis const fn wire_name(self) -> &'static str {
                match self {
                    $(Self::$variant => $wire,)+
                }
            }

            $vis fn from_wire_name(value: &str) -> Option<Self> {
                Self::ALL.into_iter().find(|variant| variant.wire_name() == value)
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.wire_name())
            }
        }
    };
}
