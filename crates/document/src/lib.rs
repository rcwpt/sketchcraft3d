//! Document model: groups, component definitions and instances, materials,
//! tags, scenes, metadata. Persisted as a versioned JSON project file.

use ca_geometry::{primitives, Mat4, Mesh, Vec3};
use ca_viewport::CameraState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FORMAT: &str = "sketchcraft3d";
pub const LEGACY_FORMAT: &str = "craftanything3d";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Material {
    pub id: u32,
    pub name: String,
    pub color: [f32; 3],
    pub opacity: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tag {
    pub id: u32,
    pub name: String,
    pub color: [f32; 3],
    pub visible: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComponentDef {
    pub id: u32,
    pub name: String,
    pub mesh: Mesh,
    pub material_id: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ObjKind {
    Group,
    Component { def_id: u32 },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Object3D {
    pub id: u32,
    pub name: String,
    pub kind: ObjKind,
    /// Inline mesh for groups; `None` for component instances.
    pub mesh: Option<Mesh>,
    pub transform: Mat4,
    pub material_id: Option<u32>,
    pub tag_id: u32,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scene {
    pub id: u32,
    pub name: String,
    pub camera: CameraState,
    pub hidden_tags: Vec<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Document {
    pub format: String,
    pub version: u32,
    pub title: String,
    #[serde(skip)]
    pub path: Option<String>,
    #[serde(skip)]
    pub modified: bool,
    pub objects: Vec<Object3D>,
    pub defs: Vec<ComponentDef>,
    pub materials: Vec<Material>,
    pub tags: Vec<Tag>,
    pub scenes: Vec<Scene>,
    pub next_id: u32,
    pub units: String,
    pub metadata: BTreeMap<String, String>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new_empty("Untitled")
    }
}

impl Document {
    pub fn new_empty(title: &str) -> Self {
        let mut doc = Document {
            format: FORMAT.to_string(),
            version: FORMAT_VERSION,
            title: title.to_string(),
            path: None,
            modified: false,
            objects: Vec::new(),
            defs: Vec::new(),
            materials: default_materials(),
            tags: vec![Tag {
                id: 0,
                name: "Untagged".to_string(),
                color: [0.62, 0.64, 0.68],
                visible: true,
            }],
            scenes: Vec::new(),
            next_id: 100,
            units: "meters".to_string(),
            metadata: BTreeMap::new(),
        };
        doc.metadata.insert("generator".into(), "SketchCraft 3D 0.1".into());
        doc
    }

    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn material(&self, id: Option<u32>) -> &Material {
        id.and_then(|i| self.materials.iter().find(|m| m.id == i))
            .unwrap_or(&self.materials[0])
    }

    pub fn material_by_name(&self, name: &str) -> Option<u32> {
        self.materials.iter().find(|m| m.name == name).map(|m| m.id)
    }

    pub fn tag(&self, id: u32) -> Option<&Tag> {
        self.tags.iter().find(|t| t.id == id)
    }

    pub fn tag_mut(&mut self, id: u32) -> Option<&mut Tag> {
        self.tags.iter_mut().find(|t| t.id == id)
    }

    pub fn add_tag(&mut self, name: &str, color: [f32; 3]) -> u32 {
        let id = self.alloc_id();
        self.tags.push(Tag {
            id,
            name: name.to_string(),
            color,
            visible: true,
        });
        id
    }

    pub fn object(&self, id: u32) -> Option<&Object3D> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn object_mut(&mut self, id: u32) -> Option<&mut Object3D> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    pub fn def_mesh<'a>(&'a self, obj: &'a Object3D) -> Option<&'a Mesh> {
        match &obj.kind {
            ObjKind::Group => obj.mesh.as_ref(),
            ObjKind::Component { def_id } => {
                self.defs.iter().find(|d| d.id == *def_id).map(|d| &d.mesh)
            }
        }
    }

    /// Effective material id, applying a component definition's default when
    /// the instance has no explicit material.
    pub fn effective_material_id(&self, obj: &Object3D) -> Option<u32> {
        if obj.material_id.is_some() {
            return obj.material_id;
        }
        if let ObjKind::Component { def_id } = obj.kind {
            return self.defs.iter().find(|d| d.id == def_id).and_then(|d| d.material_id);
        }
        None
    }

    pub fn add_object(
        &mut self,
        name: &str,
        mesh: Mesh,
        transform: Mat4,
        material_id: Option<u32>,
        tag_id: u32,
    ) -> u32 {
        let id = self.alloc_id();
        self.objects.push(Object3D {
            id,
            name: name.to_string(),
            kind: ObjKind::Group,
            mesh: Some(mesh),
            transform,
            material_id,
            tag_id,
            visible: true,
            locked: false,
        });
        self.modified = true;
        id
    }

    pub fn add_primitive(&mut self, name: &str, mesh: Mesh, at: Vec3, material: &str, tag: u32) -> u32 {
        let mat = self.material_by_name(material);
        self.add_object(name, mesh, Mat4::translation(at), mat, tag)
    }

    pub fn delete_object(&mut self, id: u32) -> bool {
        let before = self.objects.len();
        self.objects.retain(|o| o.id != id);
        let changed = before != self.objects.len();
        if changed {
            self.modified = true;
        }
        changed
    }

    pub fn duplicate_object(&mut self, id: u32) -> Option<u32> {
        let mut copy = self.object(id)?.clone();
        copy.id = self.alloc_id();
        copy.name = format!("{} copy", copy.name);
        copy.transform = Mat4::translation(Vec3::new(0.5, 0.0, 0.5)).mul(copy.transform);
        let new_id = copy.id;
        self.objects.push(copy);
        self.modified = true;
        Some(new_id)
    }

    /// Convert a group object into a component instance backed by a new
    /// definition. Returns the new definition id.
    pub fn make_component(&mut self, object_id: u32) -> Option<u32> {
        let obj = self.object(object_id)?.clone();
        let mesh = match &obj.kind {
            ObjKind::Group => obj.mesh.clone()?,
            ObjKind::Component { .. } => return None,
        };
        let def_id = self.alloc_id();
        self.defs.push(ComponentDef {
            id: def_id,
            name: obj.name.clone(),
            mesh,
            material_id: obj.material_id,
        });
        let o = self.object_mut(object_id)?;
        o.kind = ObjKind::Component { def_id };
        o.mesh = None;
        self.modified = true;
        Some(def_id)
    }

    pub fn insert_component(&mut self, def_id: u32, at: Vec3) -> Option<u32> {
        let d = self.defs.iter().find(|d| d.id == def_id)?.clone();
        let id = self.alloc_id();
        self.objects.push(Object3D {
            id,
            name: format!("{} #2", d.name),
            kind: ObjKind::Component { def_id },
            mesh: None,
            transform: Mat4::translation(at),
            material_id: None,
            tag_id: 0,
            visible: true,
            locked: false,
        });
        self.modified = true;
        Some(id)
    }

    /// World-space bounds over all visible, tagged-visible objects.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut lo: Option<Vec3> = None;
        let mut hi: Option<Vec3> = None;
        for obj in &self.objects {
            if !obj.visible || !self.tag_visible(obj.tag_id) {
                continue;
            }
            if let Some(mesh) = self.def_mesh(obj) {
                if let Some((a, b)) = mesh.bounds() {
                    let p0 = obj.transform.transform_point(a);
                    let p1 = obj.transform.transform_point(b);
                    let mn = p0.min(p1);
                    let mx = p0.max(p1);
                    lo = Some(match lo {
                        Some(v) => v.min(mn),
                        None => mn,
                    });
                    hi = Some(match hi {
                        Some(v) => v.max(mx),
                        None => mx,
                    });
                }
            }
        }
        match (lo, hi) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        }
    }

    pub fn tag_visible(&self, tag_id: u32) -> bool {
        self.tag(tag_id).map(|t| t.visible).unwrap_or(true)
    }

    pub fn save_scene(&mut self, name: &str, camera: CameraState) -> u32 {
        let id = self.alloc_id();
        let hidden_tags = self.tags.iter().filter(|t| !t.visible).map(|t| t.id).collect();
        self.scenes.push(Scene {
            id,
            name: name.to_string(),
            camera,
            hidden_tags,
        });
        self.modified = true;
        id
    }

    pub fn apply_scene(&mut self, scene_id: u32, camera: &mut CameraState) -> bool {
        let scene = match self.scenes.iter().find(|s| s.id == scene_id) {
            Some(s) => s.clone(),
            None => return false,
        };
        *camera = scene.camera;
        for t in &mut self.tags {
            t.visible = !scene.hidden_tags.contains(&t.id);
        }
        true
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn from_json(text: &str) -> Result<Document, String> {
        let mut doc: Document = serde_json::from_str(text).map_err(|e| format!("not a valid SketchCraft 3D project: {e}"))?;
        if doc.format != FORMAT && doc.format != LEGACY_FORMAT {
            return Err(format!("unexpected project format '{}'", doc.format));
        }
        if doc.version > FORMAT_VERSION {
            return Err(format!(
                "project version {} is newer than this build supports ({})",
                doc.version, FORMAT_VERSION
            ));
        }
        doc.modified = false;
        doc.path = None;
        Ok(doc)
    }

    pub fn save_to(&mut self, path: &str) -> Result<(), String> {
        let text = self.to_json()?;
        std::fs::write(path, text).map_err(|e| format!("could not write {path}: {e}"))?;
        self.path = Some(path.to_string());
        self.modified = false;
        Ok(())
    }

    pub fn load_from(path: &str) -> Result<Document, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("could not read {path}: {e}"))?;
        let mut doc = Document::from_json(&text)?;
        doc.path = Some(path.to_string());
        Ok(doc)
    }

    /// A small pavilion scene shown on first launch to demonstrate solids,
    /// components, materials, tags and scenes.
    pub fn demo() -> Document {
        let mut doc = Document::new_empty("Pavilion Study");
        let concrete = doc.material_by_name("Concrete");
        let maple = doc.material_by_name("Maple");
        let graphite = doc.material_by_name("Graphite");
        let white = doc.material_by_name("Warm White");
        let terracotta = doc.material_by_name("Terracotta");
        let ochre = doc.material_by_name("Ochre");
        let teal = doc.material_by_name("Teal");

        let ground_tag = doc.add_tag("Ground", [0.55, 0.57, 0.60]);
        let structure_tag = doc.add_tag("Structure", [0.72, 0.42, 0.26]);
        let furniture_tag = doc.add_tag("Furniture", [0.78, 0.62, 0.36]);
        let decor_tag = doc.add_tag("Decor", [0.88, 0.66, 0.25]);

        // Base slab and steps.
        doc.add_object(
            "Base slab",
            primitives::box_mesh(11.0, 0.25, 8.5),
            Mat4::IDENTITY,
            concrete,
            ground_tag,
        );
        doc.add_object(
            "Step lower",
            primitives::box_mesh(3.2, 0.14, 0.9),
            Mat4::translation(Vec3::new(0.0, 0.0, 4.7)),
            concrete,
            ground_tag,
        );
        doc.add_object(
            "Timber deck",
            primitives::box_mesh(7.2, 0.12, 5.6),
            Mat4::translation(Vec3::new(0.0, 0.25, -0.1)),
            maple,
            furniture_tag,
        );

        // Posts and walls.
        for (i, (x, z)) in [(-3.35, -2.55), (3.35, -2.55), (3.35, 2.35), (-3.35, 2.35)]
            .into_iter()
            .enumerate()
        {
            doc.add_object(
                &format!("Post {}", i + 1),
                primitives::box_mesh(0.22, 3.1, 0.22),
                Mat4::translation(Vec3::new(x, 0.37, z)),
                graphite,
                structure_tag,
            );
        }
        doc.add_object(
            "Back wall",
            primitives::box_mesh(6.7, 3.1, 0.18),
            Mat4::translation(Vec3::new(0.0, 0.37, -2.65)),
            white,
            structure_tag,
        );
        doc.add_object(
            "Feature wall",
            primitives::box_mesh(0.18, 3.1, 5.0),
            Mat4::translation(Vec3::new(-3.42, 0.37, -0.1)),
            terracotta,
            structure_tag,
        );
        doc.add_object(
            "Roof slab",
            primitives::box_mesh(8.6, 0.24, 6.6),
            Mat4::translation(Vec3::new(0.0, 3.47, -0.1)),
            white,
            structure_tag,
        );
        doc.add_object(
            "Chimney",
            primitives::cylinder_mesh(0.34, 4.9, 28),
            Mat4::translation(Vec3::new(2.15, 0.25, -1.9)),
            graphite,
            structure_tag,
        );

        // Table and stools on the deck.
        doc.add_object(
            "Table top",
            primitives::box_mesh(1.9, 0.09, 0.95),
            Mat4::translation(Vec3::new(0.4, 1.12, 0.6)),
            maple,
            furniture_tag,
        );
        for (i, (x, z)) in [(0.4 - 0.8, 0.6 - 0.35), (0.4 + 0.8, 0.6 - 0.35), (0.4 - 0.8, 0.6 + 0.35), (0.4 + 0.8, 0.6 + 0.35)]
            .into_iter()
            .enumerate()
        {
            doc.add_object(
                &format!("Table leg {}", i + 1),
                primitives::box_mesh(0.09, 0.75, 0.09),
                Mat4::translation(Vec3::new(x, 0.37, z)),
                graphite,
                furniture_tag,
            );
        }
        let stool = primitives::cylinder_mesh(0.28, 0.48, 24);
        let stool_id = doc.add_object(
            "Stool",
            stool.clone(),
            Mat4::translation(Vec3::new(-1.3, 0.37, 1.5)),
            teal,
            furniture_tag,
        );
        let stool_def = doc.make_component(stool_id).unwrap();
        doc.insert_component(stool_def, Vec3::new(-1.3, 0.37, 0.4));
        doc.insert_component(stool_def, Vec3::new(-1.3, 0.37, 2.6));

        // Decorative sculpture on a plinth.
        doc.add_object(
            "Plinth",
            primitives::box_mesh(0.9, 0.75, 0.9),
            Mat4::translation(Vec3::new(2.45, 0.37, 1.55)),
            concrete,
            decor_tag,
        );
        doc.add_object(
            "Ochre sphere",
            primitives::sphere_mesh(0.46, 32, 20),
            Mat4::translation(Vec3::new(2.45, 1.58, 1.55)),
            ochre,
            decor_tag,
        );

        // Saved scenes.
        let mut iso = CameraState::default();
        iso.target = [0.0, 1.6, 0.2];
        iso.distance = 19.0;
        iso.yaw = 0.72;
        iso.pitch = 0.42;
        doc.save_scene("Iso overview", iso);

        let mut front = CameraState::default();
        front.target = [0.0, 1.6, 0.0];
        front.distance = 16.0;
        front.yaw = 0.0;
        front.pitch = 0.12;
        doc.save_scene("Front elevation", front);

        let mut plan = CameraState::default();
        plan.target = [0.0, 0.5, 0.0];
        plan.distance = 20.0;
        plan.yaw = 0.0;
        plan.pitch = 1.44;
        plan.ortho = true;
        plan.ortho_height = 16.0;
        doc.save_scene("Plan", plan);

        doc.metadata.insert("description".into(), "Welcome pavilion study".into());
        doc.modified = false;
        doc
    }
}

pub fn default_materials() -> Vec<Material> {
    let palette: [(&str, [f32; 3], f32); 12] = [
        ("Warm White", [0.92, 0.90, 0.86], 1.0),
        ("Concrete", [0.60, 0.62, 0.64], 1.0),
        ("Graphite", [0.20, 0.21, 0.24], 1.0),
        ("Terracotta", [0.78, 0.42, 0.28], 1.0),
        ("Ochre", [0.90, 0.67, 0.24], 1.0),
        ("Sage", [0.46, 0.58, 0.42], 1.0),
        ("Teal", [0.20, 0.52, 0.55], 1.0),
        ("Slate Blue", [0.30, 0.40, 0.58], 1.0),
        ("Walnut", [0.42, 0.28, 0.18], 1.0),
        ("Maple", [0.80, 0.62, 0.38], 1.0),
        ("Glass", [0.62, 0.82, 0.88], 0.45),
        ("Signal Red", [0.82, 0.26, 0.22], 1.0),
    ];
    palette
        .iter()
        .enumerate()
        .map(|(i, (name, color, opacity))| Material {
            id: (i + 1) as u32,
            name: name.to_string(),
            color: *color,
            opacity: *opacity,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_roundtrips_through_json() {
        let mut doc = Document::demo();
        let json = doc.to_json().unwrap();
        let back = Document::from_json(&json).unwrap();
        assert_eq!(back.objects.len(), doc.objects.len());
        assert_eq!(back.defs.len(), doc.defs.len());
        assert_eq!(back.scenes.len(), 3);
        assert!(back
            .objects
            .iter()
            .any(|o| matches!(o.kind, ObjKind::Component { .. })));
        let b = back.bounds().unwrap();
        assert!(b.1.x > 5.0);
        assert!(back.objects.iter().all(|o| back.def_mesh(o).is_some()));
        doc.modified = false;
        assert!(!doc.modified);
    }

    #[test]
    fn rejects_foreign_files() {
        assert!(Document::from_json("{\"hello\":1}").is_err());
        assert!(Document::from_json("not json").is_err());
    }

    #[test]
    fn component_instances_share_definition_mesh() {
        let mut doc = Document::demo();
        let defs = doc.defs.len();
        let instances = doc
            .objects
            .iter()
            .filter(|o| matches!(o.kind, ObjKind::Component { .. }))
            .count();
        assert_eq!(defs, 1);
        assert_eq!(instances, 3);
    }
}
