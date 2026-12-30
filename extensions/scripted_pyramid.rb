# Sample SketchCraft extension (ruby subset)
# Creates a small four-sided pyramid as a group.
model = Sketchup.active_model
g = model.entities.add_group("Extension pyramid")
e = g.entities
e.add_face([[0,0,0],[0,0,2],[2,0,2],[2,0,0]])
e.add_face([[0,0,0],[2,0,0],[1,2,1]])
e.add_face([[2,0,0],[2,0,2],[1,2,1]])
e.add_face([[2,0,2],[0,0,2],[1,2,1]])
e.add_face([[0,0,2],[0,0,0],[1,2,1]])
g.transform!(Geom::Transformation.translation([4, 0, -4]))
g.material = "Ochre"
puts "Extension finished: " + g.name
