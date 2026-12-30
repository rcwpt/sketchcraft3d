//! SketchUp-style Ruby API compatibility layer implemented on top of the
//! SketchCraft document and geometry model. Support is a documented subset;
//! anything not listed in `compatibility_report()` returns a clear error.

use ca_document::{Document, *};
use ca_geometry::{Mat4, Mesh, Vec3};
use ca_ruby_runtime::{Host, RubyError, Value};
use ca_viewport::CameraState;

#[derive(Clone, Copy, Debug)]
pub struct RubyPermissions {
    pub model_write: bool,
    pub file_write: bool,
}

impl Default for RubyPermissions {
    fn default() -> Self {
        Self {
            model_write: true,
            file_write: false,
        }
    }
}

#[derive(Clone, Debug)]
enum Obj {
    Module(&'static str),
    Model,
    Entities(Option<u32>),
    Group(u32),
    Face,
    Point(Vec3),
    Vector(Vec3),
    Transformation(Mat4),
}

pub struct SketchupHost<'a> {
    pub doc: &'a mut Document,
    #[allow(dead_code)]
    pub camera: &'a mut CameraState,
    pub permissions: RubyPermissions,
    pub output: String,
    pub changed: bool,
    handles: Vec<Obj>,
}

fn float_arg(v: &Value, line: usize) -> Result<f32, RubyError> {
    Ok(v.as_num(line)? as f32)
}

fn vec_arg(v: &Value, line: usize) -> Result<Vec3, RubyError> {
    match v {
        Value::Array(items) => {
            let b = items.borrow();
            if b.len() < 3 {
                return Err(RubyError::new("expected [x, y, z]", line));
            }
            Ok(Vec3::new(
                b[0].as_num(line)? as f32,
                b[1].as_num(line)? as f32,
                b[2].as_num(line)? as f32,
            ))
        }
        Value::Host(_, _) => Err(RubyError::new(
            "pass a plain [x, y, z] array for points and vectors",
            line,
        )),
        other => Err(RubyError::new(
            format!("expected [x, y, z], got {}", other.type_name()),
            line,
        )),
    }
}

impl<'a> SketchupHost<'a> {
    pub fn new(
        doc: &'a mut Document,
        camera: &'a mut CameraState,
        permissions: RubyPermissions,
    ) -> Self {
        let mut host = Self {
            doc,
            camera,
            permissions,
            output: String::new(),
            changed: false,
            handles: Vec::new(),
        };
        host.handles.push(Obj::Module("Sketchup"));
        host.handles.push(Obj::Module("Geom"));
        host
    }

    fn add_handle(&mut self, o: Obj) -> Value {
        self.handles.push(o);
        Value::host((self.handles.len() - 1) as u32, "SketchUp object")
    }

    fn require_write(&self, line: usize) -> Result<(), RubyError> {
        if self.permissions.model_write {
            Ok(())
        } else {
            Err(RubyError::new(
                "this script does not have the 'model_write' permission",
                line,
            ))
        }
    }

    fn object_mesh_mut(&mut self, id: u32) -> Option<&mut Mesh> {
        let obj = self.doc.object_mut(id)?;
        if obj.locked {
            return None;
        }
        match &mut obj.kind {
            ObjKind::Group => obj.mesh.as_mut(),
            ObjKind::Component { .. } => None,
        }
    }

    fn add_face_to_mesh(&mut self, id: u32, points: &[Vec3], line: usize) -> Result<Value, RubyError> {
        self.require_write(line)?;
        let mesh = self
            .object_mesh_mut(id)
            .ok_or_else(|| RubyError::new("entity is locked or is a component instance", line))?;
        if points.len() < 3 {
            return Err(RubyError::new("add_face needs at least 3 points", line));
        }
        let mut idx = Vec::new();
        for p in points {
            let existing = mesh
                .vertices
                .iter()
                .position(|v| (*v - *p).length() < 1e-4);
            let vi = match existing {
                Some(i) => i as u32,
                None => mesh.add_vertex(*p),
            };
            idx.push(vi);
        }
        if idx.len() >= 3 {
            mesh.add_face(idx);
        }
        self.changed = true;
        Ok(self.add_handle(Obj::Face))
    }
}

impl<'a> Host for SketchupHost<'a> {
    fn print(&mut self, text: &str) {
        self.output.push_str(text);
    }

    fn constant(&mut self, name: &str, line: usize) -> Result<Value, RubyError> {
        match name {
            "Sketchup" => Ok(Value::host(0, "Module")),
            "Geom" => Ok(Value::host(1, "Module")),
            other => Err(RubyError::new(
                format!("unknown constant '{other}' (only Sketchup and Geom are provided)"),
                line,
            )),
        }
    }

    fn call_method(
        &mut self,
        handle: u32,
        _typename: &str,
        method: &str,
        args: Vec<Value>,
    ) -> Result<Value, RubyError> {
        let line = 0usize;
        let obj = self
            .handles
            .get(handle as usize)
            .cloned()
            .ok_or_else(|| RubyError::new("invalid object handle", line))?;
        match obj {
            Obj::Module(name) => match (name, method) {
                ("Sketchup", "active_model") => Ok(self.add_handle(Obj::Model)),
                ("Sketchup", "version") => {
                    Ok(Value::Str("SketchCraft 3D compatibility runtime 0.1".into()))
                }
                ("Geom", "Transformation") => {
                    Ok(self.add_handle(Obj::Module("Geom::Transformation")))
                }
                ("Geom", "Point3d") => Ok(self.add_handle(Obj::Module("Geom::Point3d"))),
                ("Geom", "Vector3d") => Ok(self.add_handle(Obj::Module("Geom::Vector3d"))),
                ("Geom::Transformation", "translation") => {
                    let v = vec_arg(args.first().unwrap_or(&Value::Nil), line)?;
                    Ok(self.add_handle(Obj::Transformation(Mat4::translation(v))))
                }
                ("Geom::Transformation", "scaling") => {
                    let v = vec_arg(args.first().unwrap_or(&Value::Nil), line)?;
                    Ok(self.add_handle(Obj::Transformation(Mat4::scaling(v))))
                }
                ("Geom::Point3d", "new") => {
                    let x = args.first().map(|v| float_arg(v, line)).transpose()?.unwrap_or(0.0);
                    let y = args.get(1).map(|v| float_arg(v, line)).transpose()?.unwrap_or(0.0);
                    let z = args.get(2).map(|v| float_arg(v, line)).transpose()?.unwrap_or(0.0);
                    Ok(self.add_handle(Obj::Point(Vec3::new(x, y, z))))
                }
                ("Geom::Vector3d", "new") => {
                    let x = args.first().map(|v| float_arg(v, line)).transpose()?.unwrap_or(0.0);
                    let y = args.get(1).map(|v| float_arg(v, line)).transpose()?.unwrap_or(0.0);
                    let z = args.get(2).map(|v| float_arg(v, line)).transpose()?.unwrap_or(0.0);
                    Ok(self.add_handle(Obj::Vector(Vec3::new(x, y, z))))
                }
                _ => Err(RubyError::new(
                    format!("'{}' on module {} is not implemented", method, name),
                    line,
                )),
            },
            Obj::Model => match method {
                "entities" => Ok(self.add_handle(Obj::Entities(None))),
                "title" => Ok(Value::Str(self.doc.title.clone())),
                "title=" => {
                    self.require_write(line)?;
                    self.doc.title = args.first().map(|v| v.to_display()).unwrap_or_default();
                    self.changed = true;
                    Ok(Value::Nil)
                }
                "path" => Ok(Value::Str(self.doc.path.clone().unwrap_or_default())),
                "save" => {
                    if !self.permissions.file_write {
                        return Err(RubyError::new(
                            "this script does not have the 'file_write' permission",
                            line,
                        ));
                    }
                    let path = args
                        .first()
                        .ok_or_else(|| RubyError::new("save needs a path", line))?
                        .as_str(line)?;
                    self.doc
                        .save_to(&path)
                        .map_err(|e| RubyError::new(e, line))?;
                    Ok(Value::Bool(true))
                }
                "start_operation" | "commit_operation" | "abort_operation" => Ok(Value::Bool(true)),
                _ => Err(RubyError::new(
                    format!(
                        "Model#{} is not implemented (see the compatibility report)",
                        method
                    ),
                    line,
                )),
            },
            Obj::Entities(group) => match method {
                "add_group" => {
                    self.require_write(line)?;
                    if group.is_some() {
                        return Err(RubyError::new(
                            "nested groups inside a group are not supported by this document model",
                            line,
                        ));
                    }
                    let name = match args.first() {
                        Some(Value::Str(s)) => s.clone(),
                        _ => format!("Group {}", self.doc.objects.len() + 1),
                    };
                    let id = self
                        .doc
                        .add_object(&name, Mesh::new(), Mat4::IDENTITY, None, 0);
                    self.changed = true;
                    Ok(self.add_handle(Obj::Group(id)))
                }
                "add_face" => {
                    let pts_val = args
                        .first()
                        .ok_or_else(|| RubyError::new("add_face needs an array of points", line))?;
                    let pts_arr = match pts_val {
                        Value::Array(a) => a.borrow().clone(),
                        _ => {
                            return Err(RubyError::new(
                                "add_face expects an array of [x, y, z] points",
                                line,
                            ))
                        }
                    };
                    let mut pts = Vec::new();
                    for p in &pts_arr {
                        pts.push(vec_arg(p, line)?);
                    }
                    match group {
                        Some(gid) => self.add_face_to_mesh(gid, &pts, line),
                        None => {
                            self.require_write(line)?;
                            let mut mesh = Mesh::new();
                            for p in &pts {
                                mesh.add_vertex(*p);
                            }
                            if pts.len() >= 3 {
                                mesh.add_face((0..pts.len() as u32).collect());
                            }
                            let name = format!("Face {}", self.doc.objects.len() + 1);
                            let id = self
                                .doc
                                .add_object(&name, mesh, Mat4::IDENTITY, None, 0);
                            self.changed = true;
                            Ok(self.add_handle(Obj::Group(id)))
                        }
                    }
                }
                "to_a" => {
                    let ids: Vec<u32> = match group {
                        Some(gid) => vec![gid],
                        None => self.doc.objects.iter().map(|o| o.id).collect(),
                    };
                    let mut out = Vec::new();
                    for id in ids {
                        out.push(self.add_handle(Obj::Group(id)));
                    }
                    Ok(Value::array(out))
                }
                "length" | "size" | "count" => match group {
                    Some(gid) => {
                        let n = self
                            .doc
                            .object(gid)
                            .and_then(|o| o.mesh.as_ref())
                            .map(|m| m.faces.len())
                            .unwrap_or(0);
                        Ok(Value::Num(n as f64))
                    }
                    None => Ok(Value::Num(self.doc.objects.len() as f64)),
                },
                "clear!" => {
                    self.require_write(line)?;
                    match group {
                        Some(gid) => {
                            if let Some(m) = self.object_mesh_mut(gid) {
                                m.vertices.clear();
                                m.faces.clear();
                            }
                        }
                        None => self.doc.objects.clear(),
                    }
                    self.changed = true;
                    Ok(Value::Nil)
                }
                "[]" => {
                    let idx = args.first().map(|v| v.as_num(line)).unwrap_or(Ok(0.0))? as usize;
                    let ids: Vec<u32> = match group {
                        Some(gid) => vec![gid],
                        None => self.doc.objects.iter().map(|o| o.id).collect(),
                    };
                    match ids.get(idx) {
                        Some(id) => Ok(self.add_handle(Obj::Group(*id))),
                        None => Ok(Value::Nil),
                    }
                }
                _ => Err(RubyError::new(
                    format!(
                        "Entities#{} is not implemented (use to_a.each for iteration)",
                        method
                    ),
                    line,
                )),
            },
            Obj::Group(id) => {
                let exists = self.doc.object(id).is_some();
                if !exists {
                    return match method {
                        "valid?" => Ok(Value::Bool(false)),
                        _ => Err(RubyError::new("this entity has been erased", line)),
                    };
                }
                match method {
                    "entities" => Ok(self.add_handle(Obj::Entities(Some(id)))),
                    "name" => Ok(Value::Str(
                        self.doc.object(id).map(|o| o.name.clone()).unwrap_or_default(),
                    )),
                    "name=" => {
                        self.require_write(line)?;
                        let name = args.first().map(|v| v.to_display()).unwrap_or_default();
                        if let Some(o) = self.doc.object_mut(id) {
                            o.name = name;
                        }
                        self.changed = true;
                        Ok(Value::Nil)
                    }
                    "typename" => Ok(Value::Str(
                        match self.doc.object(id).map(|o| o.kind.clone()) {
                            Some(ObjKind::Component { .. }) => "ComponentInstance",
                            _ => "Group",
                        }
                        .into(),
                    )),
                    "valid?" => Ok(Value::Bool(true)),
                    "transform!" => {
                        self.require_write(line)?;
                        let t = match args.first() {
                            Some(Value::Host(h, _)) => match self.handles.get(*h as usize) {
                                Some(Obj::Transformation(m)) => *m,
                                _ => {
                                    return Err(RubyError::new(
                                        "transform! expects a Geom::Transformation",
                                        line,
                                    ))
                                }
                            },
                            _ => {
                                return Err(RubyError::new(
                                    "transform! expects a Geom::Transformation",
                                    line,
                                ))
                            }
                        };
                        if let Some(o) = self.doc.object_mut(id) {
                            o.transform = t.mul(o.transform);
                        }
                        self.changed = true;
                        Ok(Value::Bool(true))
                    }
                    "erase!" => {
                        self.require_write(line)?;
                        self.doc.delete_object(id);
                        self.changed = true;
                        Ok(Value::Nil)
                    }
                    "hidden=" => {
                        self.require_write(line)?;
                        let hidden = args.first().map(|v| v.truthy()).unwrap_or(false);
                        if let Some(o) = self.doc.object_mut(id) {
                            o.visible = !hidden;
                        }
                        self.changed = true;
                        Ok(Value::Nil)
                    }
                    "layer=" | "material=" => {
                        self.require_write(line)?;
                        let name = args.first().map(|v| v.to_display()).unwrap_or_default();
                        if method == "layer=" {
                            let tag_id = self
                                .doc
                                .tags
                                .iter()
                                .find(|t| t.name == name)
                                .map(|t| t.id)
                                .unwrap_or_else(|| self.doc.add_tag(&name, [0.6, 0.62, 0.66]));
                            if let Some(o) = self.doc.object_mut(id) {
                                o.tag_id = tag_id;
                            }
                        } else {
                            let mid = self
                                .doc
                                .materials
                                .iter()
                                .find(|m| m.name == name)
                                .map(|m| m.id);
                            if let Some(o) = self.doc.object_mut(id) {
                                o.material_id = mid;
                            }
                        }
                        self.changed = true;
                        Ok(Value::Nil)
                    }
                    _ => Err(RubyError::new(
                        format!("Group#{} is not implemented", method),
                        line,
                    )),
                }
            }
            Obj::Face => match method {
                "typename" => Ok(Value::Str("Face".into())),
                "valid?" => Ok(Value::Bool(true)),
                _ => Err(RubyError::new(
                    format!("Face#{} is not implemented", method),
                    line,
                )),
            },
            Obj::Point(p) | Obj::Vector(p) => match method {
                "x" => Ok(Value::Num(p.x as f64)),
                "y" => Ok(Value::Num(p.y as f64)),
                "z" => Ok(Value::Num(p.z as f64)),
                "to_a" => Ok(Value::array(vec![
                    Value::Num(p.x as f64),
                    Value::Num(p.y as f64),
                    Value::Num(p.z as f64),
                ])),
                "typename" => Ok(Value::Str("Geom::Point3d".into())),
                _ => Err(RubyError::new(
                    format!("Geom point/vector method '{}' is not implemented", method),
                    line,
                )),
            },
            Obj::Transformation(_) => Err(RubyError::new(
                format!("Geom::Transformation#{} is not implemented", method),
                line,
            )),
        }
    }
}

pub struct ScriptOutcome {
    pub output: String,
    pub error: Option<String>,
    pub value: String,
    pub changed: bool,
}

/// Run a script against a document/camera with the compatibility host.
pub fn run_script(
    code: &str,
    doc: &mut Document,
    camera: &mut CameraState,
    permissions: RubyPermissions,
) -> ScriptOutcome {
    let mut host = SketchupHost::new(doc, camera, permissions);
    let result = {
        let mut interp = ca_ruby_runtime::Interpreter::new(&mut host);
        interp.run(code)
    };
    let output = host.output.clone();
    let changed = host.changed;
    match result {
        Ok(v) => ScriptOutcome {
            output,
            error: None,
            value: v.inspect(),
            changed,
        },
        Err(e) => ScriptOutcome {
            output,
            error: Some(format!("RubyError: {}", e)),
            value: String::new(),
            changed,
        },
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub status: String,
    pub note: String,
}

impl Entry {
    fn new(name: &str, status: &str, note: &str) -> Self {
        Self {
            name: name.into(),
            status: status.into(),
            note: note.into(),
        }
    }
}

pub struct CompatibilityReport {
    pub runtime: String,
    pub language: Vec<Entry>,
    pub api: Vec<Entry>,
    pub note: String,
}

pub fn compatibility_report() -> CompatibilityReport {
    let yes = "implemented";
    let no = "not implemented";
    CompatibilityReport {
        runtime: "SketchCraft embedded Ruby-subset interpreter (native Rust; no external Ruby runtime is bundled)".into(),
        language: vec![
            Entry::new("Variables, arithmetic, comparisons, boolean operators", yes, "Float, String, Array, Bool, Nil"),
            Entry::new("if / elsif / else / unless, statement modifiers", yes, ""),
            Entry::new("while loops, break, next", yes, ""),
            Entry::new("def methods, return, recursion (with limits)", yes, "step limit 2,000,000; call depth 96"),
            Entry::new("Blocks with do |x| ... end and { |x| ... } on Array#each/#map/#select", yes, "host objects iterate with .to_a.each"),
            Entry::new("String and Array helper methods", yes, "length, upcase, split, join, push, first, last, []"),
            Entry::new("puts / print / p / raise", yes, ""),
            Entry::new("require / load, gems, classes, modules, hashes, symbols, string interpolation", no, "not supported by the embedded subset"),
            Entry::new("begin / rescue / ensure, lambdas, procs, mixins, metaprogramming", no, "not supported by the embedded subset"),
            Entry::new("External file, network or process access from scripts", no, "sandboxed by design"),
        ],
        api: vec![
            Entry::new("Sketchup.active_model, Sketchup.version", yes, ""),
            Entry::new("Model#entities, #title, #title=, #path, #save", yes, "save requires file_write permission"),
            Entry::new("Model#start_operation / commit_operation / abort_operation", yes, "accepted; undo is provided by the host around each script run"),
            Entry::new("Entities#add_group, #add_face, #to_a, #length, #clear!, #[]", yes, "one level of groups; add_face expects [x, y, z] arrays"),
            Entry::new("Group#entities, #name, #name=, #transform!, #erase!, #hidden=, #layer=, #material=, #typename, #valid?", yes, ""),
            Entry::new("Geom::Transformation.translation / scaling", yes, ""),
            Entry::new("Geom::Point3d.new, Geom::Vector3d.new", yes, ""),
            Entry::new("Model#materials / #tags / #definitions, ComponentInstance editing, Face#erase!", no, "not implemented; document panels handle these"),
            Entry::new("Tools, UI, Observers, View, Renderer, Pages/Scenes, Selection, import/export via Ruby", no, "not implemented"),
            Entry::new("Extension loading and RBZ installation", "partial", "handled by the Extension Manager, not by require"),
        ],
        note: "The real SketchUp Ruby API belongs to Trimble's SketchUp runtime. This layer reimplements a small compatible subset on the SketchCraft document model; existing SketchUp extensions are not expected to run unmodified.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_builds_a_watertight_box_group() {
        let mut doc = Document::new_empty("Script Test");
        let mut cam = CameraState::default();
        let code = r#"
model = Sketchup.active_model
model.title = "Scripted"
g = model.entities.add_group("Ruby Box")
e = g.entities
e.add_face([[0,0,0],[2,0,0],[2,0,2],[0,0,2]])
e.add_face([[0,2,0],[0,2,2],[2,2,2],[2,2,0]])
e.add_face([[0,0,0],[0,2,0],[2,2,0],[2,0,0]])
e.add_face([[0,0,2],[2,0,2],[2,2,2],[0,2,2]])
e.add_face([[0,0,0],[0,0,2],[0,2,2],[0,2,0]])
e.add_face([[2,0,0],[2,2,0],[2,2,2],[2,0,2]])
g.name = "Crate"
puts g.name
g.transform!(Geom::Transformation.translation([1, 0, 1]))
"#;
        let out = run_script(code, &mut doc, &mut cam, RubyPermissions::default());
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.output, "Crate\n");
        assert_eq!(doc.title, "Scripted");
        assert_eq!(doc.objects.len(), 1);
        let obj = &doc.objects[0];
        let mesh = obj.mesh.as_ref().unwrap();
        let rep = mesh.report();
        assert!(rep.watertight, "report {:?}", rep);
        assert!((rep.volume - 8.0).abs() < 1e-3, "volume {}", rep.volume);
        assert!(
            (obj.transform.transform_point(Vec3::ZERO) - Vec3::new(1.0, 0.0, 1.0)).length() < 1e-5
        );
    }

    #[test]
    fn sandbox_denies_file_write() {
        let mut doc = Document::new_empty("Sandbox");
        let mut cam = CameraState::default();
        let out = run_script(
            "m = Sketchup.active_model\nm.save(\"C:/temp/should_not_exist.sc3d\")",
            &mut doc,
            &mut cam,
            RubyPermissions {
                model_write: true,
                file_write: false,
            },
        );
        assert!(out.error.unwrap().contains("file_write"));
    }

    #[test]
    fn unsupported_api_reports_clear_error() {
        let mut doc = Document::new_empty("Unsupported");
        let mut cam = CameraState::default();
        let out = run_script(
            "m = Sketchup.active_model\nm.active_view",
            &mut doc,
            &mut cam,
            RubyPermissions::default(),
        );
        assert!(out.error.unwrap().contains("not implemented"));
    }
}
