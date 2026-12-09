#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::service::AsciiArt;
use async_graphql::Json;

#[derive(async_graphql::SimpleObject, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AsciiArtGql {
    ascii_str: String,
    color_map: Json<serde_json::Value>,
}

impl From<AsciiArt> for AsciiArtGql {
    fn from(value: AsciiArt) -> Self {
        let color_map = value
            .color_map
            .into_iter()
            .map(|(key, color)| {
                (
                    key.to_string(),
                    serde_json::json!({
                        "red": color.red,
                        "green": color.green,
                        "blue": color.blue,
                    }),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        Self {
            ascii_str: value.ascii_str,
            color_map: Json(serde_json::Value::Object(color_map)),
        }
    }
}
