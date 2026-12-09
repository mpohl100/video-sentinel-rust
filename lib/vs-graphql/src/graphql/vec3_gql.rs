#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use vs_math3d::math::Vec3d;
use vs_core::math::Vec2D;

#[derive(async_graphql::SimpleObject, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vec3Gql {
    x: f64,
    y: f64,
    z: f64,
}

impl From<Vec3d> for Vec3Gql {
    fn from(value: Vec3d) -> Self {
        Self {
            x: value.x,
            y: value.y,
            z: value.z,
        }
    }
}

impl From<Vec2D> for Vec3Gql {
    fn from(value: Vec2D) -> Self {
        Self {
            x: value.x,
            y: value.y,
            z: 0.0,
        }
    }
}

impl From<[f64; 3]> for Vec3Gql {
    fn from(value: [f64; 3]) -> Self {
        Self {
            x: value[0],
            y: value[1],
            z: value[2],
        }
    }
}
