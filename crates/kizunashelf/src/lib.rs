macro_rules! dto {
    () => {};
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $($fields:tt)*
        }
        $($rest:tt)*
    ) => {
        dto!(@struct [$(#[$meta])*] $name [] $($fields)*);
        dto!($($rest)*);
    };
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $($body:tt)*
        }
        $($rest:tt)*
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, schemars::JsonSchema, serde::Deserialize, serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name {
            $($body)*
        }
        dto!($($rest)*);
    };

    (@struct [$(#[$smeta:meta])*] $name:ident [$($out:tt)*]) => {
        $(#[$smeta])*
        #[derive(Clone, Debug, schemars::JsonSchema, serde::Deserialize, serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $($out)*
        }
    };
    (@struct [$(#[$smeta:meta])*] $name:ident [$($out:tt)*]
        $(#[$fmeta:meta])* opt $field:ident : $ty:ty $(, $($rest:tt)*)?
    ) => {
        dto!(@struct [$(#[$smeta])*] $name [
            $($out)*
            $(#[$fmeta])*
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub $field: Option<$ty>,
        ] $($($rest)*)?);
    };
    (@struct [$(#[$smeta:meta])*] $name:ident [$($out:tt)*]
        $(#[$fmeta:meta])* vec $field:ident : $ty:ty $(, $($rest:tt)*)?
    ) => {
        dto!(@struct [$(#[$smeta])*] $name [
            $($out)*
            $(#[$fmeta])*
            #[serde(default, skip_serializing_if = "Vec::is_empty")]
            pub $field: Vec<$ty>,
        ] $($($rest)*)?);
    };
    (@struct [$(#[$smeta:meta])*] $name:ident [$($out:tt)*]
        $(#[$fmeta:meta])* $vis:vis $field:ident : $ty:ty $(, $($rest:tt)*)?
    ) => {
        dto!(@struct [$(#[$smeta])*] $name [
            $($out)*
            $(#[$fmeta])*
            $vis $field: $ty,
        ] $($($rest)*)?);
    };
}

pub mod analytics;
pub mod api;
pub mod body_tasks;
pub mod calendar;
pub mod contract;
pub mod daily_notes;
pub mod dates;
pub mod entities;
pub mod episodes;
pub mod languages;
pub mod library;
pub mod lists;
pub mod markdown;
#[cfg(not(target_os = "ios"))]
pub mod mcp;
pub mod presets;
pub mod ratings;
pub mod relations;
pub mod secrets;
pub mod smart_lists;
pub mod status;
pub mod types;
pub mod vfs;
