//! SketchCraft 3D mesh geometry kernel.
//!
//! Pure Rust, no UI or GPU dependencies. Provides vector/matrix math, a polygon
//! mesh representation with face/edge topology queries, validation, primitives,
//! extrusion, inset, repair, spatial queries and ray casting.

pub mod math;
pub mod mesh;
pub mod ops;
pub mod primitives;
pub mod topology;

pub use math::{Mat4, Vec2, Vec3};
pub use mesh::{Face, Mesh, MeshReport};
pub use ops::Hit;
