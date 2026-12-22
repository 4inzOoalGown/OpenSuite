import type { ApiError } from './api';
import { fmtNumber, type Locale } from './model';

const en = {
  appName: 'OpenMesh3D', open: 'Open', openTitle: 'Open mesh file', openHint: 'STL (ASCII or binary), OBJ, PLY (ASCII or binary) or 3MF. The file is only read, never changed.',
  pathPlaceholder: 'Path of a .stl, .obj, .ply or .3mf file', browse: 'Browse…', unitOnImport: 'Unit', unitFromFile: 'From file (3MF) or default', cancel: 'Cancel', close: 'Close', save: 'Save', apply: 'Apply', run: 'Run', remove: 'Remove',
  add: 'Add', addShape: 'Add shape', 'shape.cube': 'Cube', 'shape.sphere': 'Sphere', 'shape.cylinder': 'Cylinder', 'shape.torus': 'Torus', shapeSize: 'Size',
  export: 'Export', exportTitle: 'Export', exportWhat: 'Objects', exportSelected: 'Selected object', exportVisible: 'All visible objects ({n})', format: 'Format', asciiOption: 'ASCII instead of binary', exportUnit: 'Unit in file',
  exportPath: 'Target file', exportDone: 'Exported {n}', exportNoteStl: 'STL has no unit; coordinates are written as they are.', exportNote3mf: '3MF stores the unit; objects in other units are converted.',
  undo: 'Undo', redo: 'Redo', undone: 'Undone: {op}', redone: 'Redone: {op}', nothingToUndo: 'Nothing to undo',
  settings: 'Settings', settingsSaved: 'Settings saved', language: 'Language', theme: 'Appearance', 'theme.system': 'Follow system', 'theme.light': 'Light', 'theme.dark': 'Dark',
  defaultUnit: 'Default unit for STL, OBJ and PLY', weldTolerance: 'Weld tolerance', weldToleranceHint: 'Vertices closer than this are merged by “Weld” (in the object unit).', dataFolder: 'Data folder', versionLabel: 'Version', booleanEngine: 'Boolean engine',
  'mode.shaded': 'Shaded', 'mode.wireframe': 'Wireframe', 'mode.xray': 'X-ray', viewMode: 'Display', fit: 'Fit', 'view.iso': 'Isometric', 'view.top': 'Top', 'view.front': 'Front', 'view.right': 'Right', 'view.bottom': 'Bottom', viewPreset: 'View',
  'tool.select': 'Select', 'tool.distance': 'Distance', 'tool.angle': 'Angle', 'tool.edge': 'Edge length', 'tool.thickness': 'Wall thickness', 'tool.faceToBed': 'Face to bed', tools: 'Tools',
  'hint.distance1': 'Click the first point', 'hint.distance2': 'Click the second point (Esc cancels)', 'hint.angle1': 'Click the first point of the angle', 'hint.angle2': 'Click the vertex of the angle', 'hint.angle3': 'Click the third point',
  'hint.edge': 'Click near an edge to measure its length', 'hint.thickness': 'Click a surface to measure the wall thickness behind it', 'hint.faceToBed': 'Click the face that should lie on the bed',
  objects: 'Objects', searchObjects: 'Filter objects', noObjects: 'No mesh loaded', noObjectsHint: 'Open an STL, OBJ, PLY or 3MF file, or add a shape to try the tools.', visible: 'Visible', partsN: '{n} groups', 'partsN.one': '1 group',
  noWebGl: '3D view not available: WebGL could not be started. Analysis, repair and export still work.', inspector: 'Inspector', selectObject: 'Select an object in the list or the view.',
  'tab.object': 'Object', 'tab.analysis': 'Analysis', 'tab.repair': 'Repair', 'tab.modify': 'Modify', 'tab.measure': 'Measure', 'tab.print': 'Print',
  name: 'Name', source: 'Source', notFromFile: 'Created in OpenMesh3D', unit: 'Unit', vertices: 'Vertices', triangles: 'Triangles', size: 'Size (X / Y / Z)', min: 'Minimum', max: 'Maximum', groups: 'Groups', materials: 'Material references', materialNote: 'Materials are kept as names and library references only.',
  importNotes: 'Import notes', transform: 'Transform', translate: 'Move', rotate: 'Rotate (°)', scale: 'Scale', uniform: 'Uniform', placeOnBed: 'Place on bed', centerXY: 'Center on bed', history: 'History', noHistory: 'No changes yet',
  'unit.micron': 'Micrometre', 'unit.millimeter': 'Millimetre', 'unit.centimeter': 'Centimetre', 'unit.meter': 'Metre', 'unit.inch': 'Inch', 'unit.foot': 'Foot',
  analyze: 'Analyze', analyzing: 'Analyzing…', notAnalyzed: 'Not analyzed since the last change.', analysisFor: 'Analysis of revision {rev}', showOnModel: 'Show', geometry: 'Geometry', topology: 'Topology and defects',
  area: 'Surface area', volume: 'Volume', volumeUnreliable: 'not reliable: mesh is open or inconsistently oriented', shells: 'Shells', edgesCount: 'Edges', unusedVertices: 'Unused vertices',
  'chk.closed': 'Closed (watertight)', 'chk.boundary': 'Boundary edges', 'chk.holes': 'Holes', 'chk.nonmanifold': 'Non-manifold edges', 'chk.nm_vertices': 'Non-manifold vertices', 'chk.inconsistent': 'Inconsistent winding',
  'chk.inward': 'Inward-facing shells', 'chk.degenerate': 'Degenerate triangles', 'chk.duplicate': 'Duplicate triangles', 'chk.intersecting': 'Self-intersecting triangles', 'chk.thin': 'Thin walls (sampled)',
  yes: 'Yes', no: 'No', notChecked: 'not checked', truncatedPairs: 'first {n} pairs only', wallEstimate: 'Thinnest wall {v} (estimate, {n} rays)', wallUnavailable: 'Unavailable: no ray hit an opposite wall',
  wallUnreliable: 'Mesh is not closed: wall thickness is a rough estimate', timing: 'Timing', shellTable: 'Shells', holeTable: 'Holes', 'col.faces': 'Triangles', 'col.area': 'Area', 'col.volume': 'Volume', 'col.closed': 'Closed', 'col.edges': 'Edges', 'col.perimeter': 'Perimeter', 'col.center': 'Centre',
  inwardTag: 'inward', complexTag: 'not simple', openChain: 'open chain', moreRows: '{n} more not listed',
  autoRepair: 'Auto repair', autoRepairHint: 'Weld, remove degenerate and duplicate triangles, make manifold, fill holes, orient outward.', repairOps: 'Single operations',
  'op.weld': 'Weld vertices', 'op.remove_degenerate': 'Remove degenerate triangles', 'op.remove_duplicates': 'Remove duplicate triangles', 'op.unify_winding': 'Unify winding', 'op.orient_outward': 'Orient normals outward',
  'op.fill_holes': 'Fill holes', 'op.remove_small_shells': 'Remove small shells', 'op.make_manifold': 'Make manifold', 'op.recompute_normals': 'Recompute normals', 'op.auto': 'Auto repair', 'op.simplify': 'Simplify', 'op.remesh': 'Remesh',
  'op.smooth': 'Smooth', 'op.transform': 'Transform', 'op.place_on_bed': 'Place on bed', 'op.center': 'Center on bed', 'op.face_to_bed': 'Face to bed', 'op.icp': 'ICP alignment',
  'opHint.weld': 'Merge vertices closer than the tolerance.', 'opHint.remove_degenerate': 'Zero-area triangles; slivers are flipped into their neighbour, short edges collapsed.', 'opHint.remove_duplicates': 'Triangles that use the same three vertices.',
  'opHint.unify_winding': 'Make neighbouring triangles agree on their orientation.', 'opHint.orient_outward': 'Unify winding, then flip closed shells with negative volume.', 'opHint.fill_holes': 'Ear clipping for planar loops, minimum-area triangulation otherwise.',
  'opHint.remove_small_shells': 'Remove shells with at most this many triangles.', 'opHint.make_manifold': 'Split vertices shared by separate fans; drop extra triangles on edges used more than twice.', 'opHint.recompute_normals': 'Area-weighted vertex normals for export.',
  tolerance: 'Tolerance', maxEdges: 'Largest hole (edges)', maxFaces: 'Max. triangles per shell', keepLargest: 'Keep only the largest shell', lastChange: 'Last change', noChange: 'Nothing changed',
  'chg.merged': '{n} vertices merged', 'chg.split': '{n} vertices split', 'chg.removedFaces': '{n} triangles removed', 'chg.addedFaces': '{n} triangles added', 'chg.flipped': '{n} triangles flipped', 'chg.holesFilled': '{n} holes filled',
  'chg.holesUnfilled': '{n} holes not filled', 'chg.shellsRemoved': '{n} shells removed', 'chg.removedVertices': '{n} unused vertices removed', 'chg.moved': '{n} vertices moved', 'chg.conflicts': '{n} edges could not be oriented consistently',
  'chg.merged.one': '1 vertex merged', 'chg.split.one': '1 vertex split', 'chg.removedFaces.one': '1 triangle removed', 'chg.addedFaces.one': '1 triangle added', 'chg.flipped.one': '1 triangle flipped', 'chg.holesFilled.one': '1 hole filled',
  'chg.holesUnfilled.one': '1 hole not filled', 'chg.shellsRemoved.one': '1 shell removed', 'chg.removedVertices.one': '1 unused vertex removed', 'chg.moved.one': '1 vertex moved', 'chg.conflicts.one': '1 edge could not be oriented consistently',
  counts: '{v} vertices, {f} triangles', countsChange: 'Triangles {a} → {b}, vertices {c} → {d}', unfilledHoles: 'Holes not filled', 'reason.too_large': 'too large for the limit', 'reason.non_simple_loop': 'loop touches itself',
  'reason.open_chain': 'boundary does not close', 'reason.no_valid_triangulation': 'no valid triangulation', 'reason.ear_clipping_failed': 'triangulation failed', 'reason.too_few_edges': 'fewer than three edges', undoHint: 'Every operation can be undone (Ctrl+Z).',
  'note.non_orientable': 'Some shells cannot be oriented consistently (Möbius-like).', 'note.faces_removed_on_nonmanifold_edges': 'Triangles on edges with more than two triangles were removed.', 'note.target_not_reached': 'Target not reached: further collapses would damage the shape.',
  'note.would_remove_everything': 'Nothing removed: every shell matched.', 'note.degenerate_removed_without_neighbor': 'Some slivers had no usable neighbour and were removed.', 'note.normals_recomputed': 'Vertex normals recomputed.', 'note.invalid_edge_length': 'Invalid edge length.', 'note.face_limit_reached': 'Stopped at the triangle limit.',
  simplify: 'Simplify (quadric error)', targetFaces: 'Target triangles', ratio: 'Ratio', maxError: 'Max. error', simplifyHint: 'Edge collapses with quadric error metrics; boundaries are preserved.', simplifyDone: '{a} → {b} triangles, largest error {e}',
  remesh: 'Isotropic remesh', edgeLength: 'Target edge length', iterations: 'Iterations', featureAngle: 'Feature angle (°)', remeshHint: 'Split, collapse, flip and smooth towards the target length; edges sharper than the feature angle are kept.',
  smooth: 'Smooth (Taubin)', lambda: 'λ', mu: 'μ', smoothHint: 'Two-step Laplacian smoothing that does not shrink the mesh like plain Laplacian smoothing. Boundary vertices stay fixed.',
  booleans: 'Boolean', booleanA: 'A (selected)', booleanB: 'B', 'bool.union': 'Union', 'bool.difference': 'Difference A − B', 'bool.intersection': 'Intersection', booleanHint: 'Both meshes must be closed, manifold and oriented outward. Engine: boolmesh (Manifold algorithm in Rust).', booleanDone: '{n} created in {ms}',
  icp: 'ICP alignment', icpSource: 'Move (selected)', icpTarget: 'Onto', icpHint: 'Iterative closest point: moves the selected mesh rigidly onto the target surface.', icpDone: 'RMS {a} → {b} after {n} iterations', icpRms: 'RMS error', icpIterations: 'Iterations', icpNotConverged: 'not converged',
  noOtherObject: 'Add a second object first', measurements: 'Measurements', noMeasures: 'No measurements yet. Pick a tool in the toolbar.', clearAll: 'Clear all', 'm.distance': 'Distance', 'm.angle': 'Angle', 'm.edge': 'Edge', 'm.thickness': 'Wall', 'col.type': 'Type', 'col.value': 'Value', 'col.object': 'Object',
  dxdydz: 'ΔX / ΔY / ΔZ', noHitBehind: 'No opposite wall found behind this point', section: 'Cross-section', sectionOn: 'Show section', axis: 'Plane normal', position: 'Position', sectionArea: 'Area', sectionPerimeter: 'Perimeter', sectionLoops: 'Loops', sectionOpen: '{n} open chains: mesh is not closed here',
  overhang: 'Overhang', overhangAngle: 'Angle from vertical (°)', overhangResult: '{n} triangles, {a} ({p} % of the surface)', overhangHint: 'Downward faces steeper than the angle; faces on the bed are excluded.', bedFaces: 'On the bed: {n} triangles',
  printCheck: 'Printability check', printHint: 'Heuristic checks for FDM/SLA printing. Results marked ~ are estimates and can miss or over-report problems.', minWall: 'Min. wall (mm)', minFeature: 'Min. feature (mm)', buildVolume: 'Build volume X / Y / Z (mm)', maxOverhang: 'Max. overhang (% of area)',
  runCheck: 'Run check', saveDefaults: 'Save as default', verdict: 'Result', 'verdict.ok': 'No problems found', 'verdict.warn': 'Printable with warnings', 'verdict.fail': 'Not printable as is',
  'status.ok': 'OK', 'status.warn': 'Warning', 'status.fail': 'Problem', 'status.unavailable': 'Unavailable', heuristicMark: '~ heuristic',
  'pc.watertight': 'Watertight', 'pc.orientation': 'Normals oriented', 'pc.self_intersections': 'Self-intersections', 'pc.degenerate': 'Degenerate or duplicate', 'pc.min_wall': 'Minimum wall', 'pc.min_feature': 'Small features',
  'pc.overhang': 'Overhang area', 'pc.build_volume': 'Fits build volume', 'pc.on_bed': 'On the bed (Z min)', check: 'Check', status: 'Status', valueLimit: 'Value / limit',
  sbObjects: '{n} objects', 'sbObjects.one': '1 object', sbTriangles: '{n} triangles', sbRender: 'Frame {ms}', sbData: 'Data: {p}', sbSelected: 'Selected: {n}', working: 'Working…', lastOp: '{op}: {ms}',
  removeTitle: 'Remove {n}?', removeBody: 'The object is removed from the workspace. Files on disk are not touched. This cannot be undone.', removed: '{n} removed', duplicate: 'Duplicate', rename: 'Rename', properties: 'Properties',
  opened: '{n} opened', 'opened.many': '{n} objects opened', loadMs: 'read in {ms}', failed: 'Action failed', desktopOnly: 'File dialogs are only available in the desktop app. Type the path instead.',
  legend: 'Highlighted', hideHighlights: 'Clear highlights', backfaceNote: 'Orange: back side of triangles (holes or flipped normals)', resizeTree: 'Resize object list', resizeInspector: 'Resize inspector', moveTo: 'X / Y / Z',
  'err.io': 'File error: {message}', 'err.parse': 'Could not read the {format} file: {message}', 'err.index_out_of_range': 'Invalid file: {message}', 'err.too_large': 'File is larger than the limit of {limit} bytes',
  'err.too_many_triangles': 'Too many triangles (limit {limit})', 'err.too_many_vertices': 'Too many vertices (limit {limit})', 'err.unknown_format': 'Unknown format. Supported: STL, OBJ, PLY, 3MF', 'err.no_object': 'The object no longer exists',
  'err.boolean_needs_closed': 'Boolean needs closed, manifold meshes: run Auto repair on {operand} first', 'err.boolean_needs_outward': 'Normals of {operand} point inward: run “Orient normals outward” first', 'err.boolean_failed': 'Boolean failed: {message}',
  'err.bad_args': 'Invalid input: {message}', 'err.bad_unit': 'Unknown unit', 'err.bad_name': 'Name must be 1 to 200 characters', 'err.no_folder': 'Target folder does not exist: {path}', 'err.nothing_to_undo': 'Nothing to undo or redo',
  'err.bad_edge_length': 'Edge length out of range for this mesh (minimum about {min})', 'err.icp_failed': 'ICP needs vertices in the moved mesh and triangles in the target', 'err.unreachable': 'Service not reachable', 'err.desktop_only': 'Only available in the desktop app', 'err.nothing_to_export': 'Nothing to export',
  'warn.polygons_triangulated': '{n} polygons triangulated', 'warn.stored_normal_disagrees': '{n} stored normals disagree with the winding', 'warn.lines_ignored': '{n} unsupported lines ignored', 'warn.normals_recomputed': '{n} vertex normals ignored (recomputed)',
  'warn.texcoords_ignored': '{n} texture coordinates ignored', 'warn.trailing_bytes': '{n} extra bytes after the last triangle', 'warn.non_finite_skipped': '{n} triangles with invalid numbers skipped', 'warn.no_faces': 'File has no faces',
  'warn.faces_with_fewer_than_3_vertices': '{n} faces with fewer than 3 vertices skipped', 'warn.other_elements_skipped': '{n} other elements skipped', 'warn.unknown_unit': 'Unknown unit; millimetres assumed', 'warn.unexpected_namespace': 'Unexpected XML namespace',
  'warn.required_extensions_ignored': '{n} required 3MF extensions not supported (geometry read anyway)', 'warn.no_build_items': 'No build items: all mesh objects imported', 'warn.non_model_objects': '{n} support or other objects imported as meshes',
  'note.unknown_operation': 'Unknown operation.', 'note.open_shells_skipped': '{n} open shells skipped (orientation needs closed shells).', 'note.collapses': '{n} edge collapses', 'note.splits': '{n} edge splits', 'note.flips': '{n} edge flips', 'err.internal': 'Internal error: {message}', 'err.non_finite': 'Invalid number in the input', 'err.unknown_command': 'Unknown command: {message}',
  split: 'Split', splitPlane: 'Show plane', splitHint: 'Cuts a closed mesh with a plane into two closed parts. The original comes back with Undo.', splitRun: 'Split', splitFit: 'Split to fit my printer…', axisFree: 'Free',
  direction: 'Direction X / Y / Z', pins: 'Add pins and matching holes', pinCount: 'Pins per cut', pinDiameter: 'Diameter', pinLength: 'Length', pinClearance: 'Clearance per side', planSize: 'Size {s} mm, build volume {b} mm',
  planFits: 'The object already fits. No cut needed.', planCuts: '{n} parts with {c} cuts', planShow: 'Show this plane', planRun: 'Cut into {n} parts', splitDone: '{n} closed parts, volume difference {d} %.',
  pinsDone: '{n} pins with holes.', 'pinsDone.one': '1 pin with hole.', pinsFewer: 'Only {a} of {b} pins had room.', arrange: 'Arrange on the bed', arrangeHint: 'Places the visible objects side by side on the bed, without overlap. The bed is centred on X/Y 0.',
  arrangeRun: 'Arrange', copies: 'Number', gap: 'Gap between objects', mayTurn: 'May turn by 90°', noVisible: 'No visible object', arrangeDone: '{a} of {b} placed', leftTooLarge: '{n}: larger than the build volume',
  leftNoRoom: '{n}: no room for {m} of {c}', leftBeside: 'What has no place at all lies beside the bed.', material: 'Material (estimate)',
  materialHint: 'Volume times density. “With infill” is a rough estimate from wall and infill, without supports or waste.', materialKind: 'Material', materialOwn: 'Own value', density: 'Density', infill: 'Infill',
  shellWall: 'Wall thickness', solidG: 'Solid g', printedG: 'With infill g', total: 'Total', materialOpen: '{n} objects are not closed and not counted. Repair them first.',
  'materialOpen.one': '1 object is not closed and not counted. Repair it first.', 'op.split': 'Split', 'op.arrange': 'Arrange on the bed', 'stage.split': 'Splitting',
  'err.split_failed': 'The mesh cannot be cut cleanly here. Nothing was changed. Move the plane a little or run Auto repair first.', 'err.split_needs_closed': 'Splitting needs a closed, manifold mesh. Run Auto repair first.',
  'err.split_needs_outward': 'The normals point inward. Run “Orient normals outward” first.', 'err.plane_misses': 'The plane does not cut the object.', 'err.bad_pins': 'Pin values are out of range.',
  'err.pins_no_room': 'No room for a pin of this size at the cut. Nothing was changed. Use a thinner or shorter pin.',
  'err.pins_failed': 'The pins could not be added cleanly. Nothing was changed. Try other pin values or split without pins.', 'err.pins_too_long': 'The pins are too long for these parts.',
  'err.too_many_parts': 'More than {limit} parts would be needed.', 'err.already_fits': 'The object already fits.', 'err.too_many_copies': 'Too many objects (limit {limit}).',
  'err.undo_later_first': '“{name}” was changed later. Undo or redo that first.',
  'stage.read': 'Reading', 'stage.analyze': 'Analyzing', progress: '{s} {p} %',
};

type Dict = Record<keyof typeof en, string>;

const de: Dict = {
  appName: 'OpenMesh3D', open: 'Öffnen', openTitle: 'Netzdatei öffnen', openHint: 'STL (ASCII oder binär), OBJ, PLY (ASCII oder binär) oder 3MF. Die Datei wird nur gelesen, nie verändert.',
  pathPlaceholder: 'Pfad einer .stl-, .obj-, .ply- oder .3mf-Datei', browse: 'Durchsuchen…', unitOnImport: 'Einheit', unitFromFile: 'Aus Datei (3MF) oder Standard', cancel: 'Abbrechen', close: 'Schliessen', save: 'Speichern', apply: 'Anwenden', run: 'Ausführen', remove: 'Entfernen',
  add: 'Hinzufügen', addShape: 'Form hinzufügen', 'shape.cube': 'Würfel', 'shape.sphere': 'Kugel', 'shape.cylinder': 'Zylinder', 'shape.torus': 'Torus', shapeSize: 'Grösse',
  export: 'Exportieren', exportTitle: 'Exportieren', exportWhat: 'Objekte', exportSelected: 'Ausgewähltes Objekt', exportVisible: 'Alle sichtbaren Objekte ({n})', format: 'Format', asciiOption: 'ASCII statt binär', exportUnit: 'Einheit in der Datei',
  exportPath: 'Zieldatei', exportDone: '{n} exportiert', exportNoteStl: 'STL kennt keine Einheit; die Koordinaten werden unverändert geschrieben.', exportNote3mf: '3MF speichert die Einheit; Objekte in anderen Einheiten werden umgerechnet.',
  undo: 'Rückgängig', redo: 'Wiederholen', undone: 'Rückgängig: {op}', redone: 'Wiederholt: {op}', nothingToUndo: 'Nichts rückgängig zu machen',
  settings: 'Einstellungen', settingsSaved: 'Einstellungen gespeichert', language: 'Sprache', theme: 'Darstellung', 'theme.system': 'Wie System', 'theme.light': 'Hell', 'theme.dark': 'Dunkel',
  defaultUnit: 'Standardeinheit für STL, OBJ und PLY', weldTolerance: 'Toleranz zum Verschweissen', weldToleranceHint: 'Punkte, die näher beieinander liegen, werden von «Verschweissen» zusammengeführt (in der Objekteinheit).', dataFolder: 'Datenordner', versionLabel: 'Version', booleanEngine: 'Boolesche Operationen',
  'mode.shaded': 'Schattiert', 'mode.wireframe': 'Drahtgitter', 'mode.xray': 'Röntgen', viewMode: 'Darstellung', fit: 'Einpassen', 'view.iso': 'Isometrisch', 'view.top': 'Oben', 'view.front': 'Vorne', 'view.right': 'Rechts', 'view.bottom': 'Unten', viewPreset: 'Ansicht',
  'tool.select': 'Auswählen', 'tool.distance': 'Abstand', 'tool.angle': 'Winkel', 'tool.edge': 'Kantenlänge', 'tool.thickness': 'Wandstärke', 'tool.faceToBed': 'Fläche aufs Bett', tools: 'Werkzeuge',
  'hint.distance1': 'Ersten Punkt anklicken', 'hint.distance2': 'Zweiten Punkt anklicken (Esc bricht ab)', 'hint.angle1': 'Ersten Punkt des Winkels anklicken', 'hint.angle2': 'Scheitelpunkt anklicken', 'hint.angle3': 'Dritten Punkt anklicken',
  'hint.edge': 'In die Nähe einer Kante klicken, um ihre Länge zu messen', 'hint.thickness': 'Oberfläche anklicken, um die Wandstärke dahinter zu messen', 'hint.faceToBed': 'Fläche anklicken, die auf dem Bett liegen soll',
  objects: 'Objekte', searchObjects: 'Objekte filtern', noObjects: 'Kein Netz geladen', noObjectsHint: 'Eine STL-, OBJ-, PLY- oder 3MF-Datei öffnen oder eine Form hinzufügen, um die Werkzeuge auszuprobieren.', visible: 'Sichtbar', partsN: '{n} Gruppen', 'partsN.one': '1 Gruppe',
  noWebGl: '3D-Ansicht nicht verfügbar: WebGL konnte nicht gestartet werden. Analyse, Reparatur und Export funktionieren trotzdem.', inspector: 'Inspektor', selectObject: 'Ein Objekt in der Liste oder in der Ansicht auswählen.',
  'tab.object': 'Objekt', 'tab.analysis': 'Analyse', 'tab.repair': 'Reparatur', 'tab.modify': 'Ändern', 'tab.measure': 'Messen', 'tab.print': 'Druck',
  name: 'Name', source: 'Quelle', notFromFile: 'In OpenMesh3D erstellt', unit: 'Einheit', vertices: 'Punkte', triangles: 'Dreiecke', size: 'Grösse (X / Y / Z)', min: 'Minimum', max: 'Maximum', groups: 'Gruppen', materials: 'Materialverweise', materialNote: 'Materialien werden nur als Namen und Bibliotheksverweise übernommen.',
  importNotes: 'Hinweise zum Import', transform: 'Transformieren', translate: 'Verschieben', rotate: 'Drehen (°)', scale: 'Skalieren', uniform: 'Gleichmässig', placeOnBed: 'Aufs Bett legen', centerXY: 'Auf dem Bett zentrieren', history: 'Verlauf', noHistory: 'Noch keine Änderungen',
  'unit.micron': 'Mikrometer', 'unit.millimeter': 'Millimeter', 'unit.centimeter': 'Zentimeter', 'unit.meter': 'Meter', 'unit.inch': 'Zoll', 'unit.foot': 'Fuss',
  analyze: 'Analysieren', analyzing: 'Wird analysiert…', notAnalyzed: 'Seit der letzten Änderung nicht analysiert.', analysisFor: 'Analyse von Revision {rev}', showOnModel: 'Zeigen', geometry: 'Geometrie', topology: 'Topologie und Fehler',
  area: 'Oberfläche', volume: 'Volumen', volumeUnreliable: 'nicht verlässlich: Netz ist offen oder uneinheitlich orientiert', shells: 'Schalen', edgesCount: 'Kanten', unusedVertices: 'Unbenutzte Punkte',
  'chk.closed': 'Geschlossen (wasserdicht)', 'chk.boundary': 'Randkanten', 'chk.holes': 'Löcher', 'chk.nonmanifold': 'Nicht-mannigfaltige Kanten', 'chk.nm_vertices': 'Nicht-mannigfaltige Punkte', 'chk.inconsistent': 'Uneinheitliche Orientierung',
  'chk.inward': 'Schalen nach innen', 'chk.degenerate': 'Entartete Dreiecke', 'chk.duplicate': 'Doppelte Dreiecke', 'chk.intersecting': 'Sich schneidende Dreiecke', 'chk.thin': 'Dünne Wände (Stichprobe)',
  yes: 'Ja', no: 'Nein', notChecked: 'nicht geprüft', truncatedPairs: 'nur die ersten {n} Paare', wallEstimate: 'Dünnste Wand {v} (Schätzung, {n} Strahlen)', wallUnavailable: 'Nicht verfügbar: kein Strahl traf eine gegenüberliegende Wand',
  wallUnreliable: 'Netz ist nicht geschlossen: Wandstärke ist nur eine grobe Schätzung', timing: 'Laufzeit', shellTable: 'Schalen', holeTable: 'Löcher', 'col.faces': 'Dreiecke', 'col.area': 'Fläche', 'col.volume': 'Volumen', 'col.closed': 'Geschlossen', 'col.edges': 'Kanten', 'col.perimeter': 'Umfang', 'col.center': 'Mitte',
  inwardTag: 'nach innen', complexTag: 'nicht einfach', openChain: 'offene Kette', moreRows: '{n} weitere nicht aufgeführt',
  autoRepair: 'Automatisch reparieren', autoRepairHint: 'Verschweissen, entartete und doppelte Dreiecke entfernen, mannigfaltig machen, Löcher füllen, nach aussen orientieren.', repairOps: 'Einzelne Schritte',
  'op.weld': 'Punkte verschweissen', 'op.remove_degenerate': 'Entartete Dreiecke entfernen', 'op.remove_duplicates': 'Doppelte Dreiecke entfernen', 'op.unify_winding': 'Orientierung vereinheitlichen', 'op.orient_outward': 'Normalen nach aussen richten',
  'op.fill_holes': 'Löcher füllen', 'op.remove_small_shells': 'Kleine Schalen entfernen', 'op.make_manifold': 'Mannigfaltig machen', 'op.recompute_normals': 'Normalen neu berechnen', 'op.auto': 'Automatisch reparieren', 'op.simplify': 'Vereinfachen', 'op.remesh': 'Neu vernetzen',
  'op.smooth': 'Glätten', 'op.transform': 'Transformieren', 'op.place_on_bed': 'Aufs Bett legen', 'op.center': 'Auf dem Bett zentrieren', 'op.face_to_bed': 'Fläche aufs Bett', 'op.icp': 'ICP-Ausrichtung',
  'opHint.weld': 'Punkte zusammenführen, die näher als die Toleranz liegen.', 'opHint.remove_degenerate': 'Dreiecke ohne Fläche; Splitter werden in den Nachbarn geklappt, kurze Kanten zusammengezogen.', 'opHint.remove_duplicates': 'Dreiecke mit denselben drei Punkten.',
  'opHint.unify_winding': 'Benachbarte Dreiecke gleich orientieren.', 'opHint.orient_outward': 'Orientierung vereinheitlichen, dann geschlossene Schalen mit negativem Volumen umdrehen.', 'opHint.fill_holes': 'Ohrenschnitt für ebene Ränder, sonst Triangulierung mit minimaler Fläche.',
  'opHint.remove_small_shells': 'Schalen mit höchstens so vielen Dreiecken entfernen.', 'opHint.make_manifold': 'Punkte trennen, die getrennte Fächer verbinden; überzählige Dreiecke an Kanten mit mehr als zwei Dreiecken entfernen.', 'opHint.recompute_normals': 'Flächengewichtete Punktnormalen für den Export.',
  tolerance: 'Toleranz', maxEdges: 'Grösstes Loch (Kanten)', maxFaces: 'Max. Dreiecke pro Schale', keepLargest: 'Nur die grösste Schale behalten', lastChange: 'Letzte Änderung', noChange: 'Nichts geändert',
  'chg.merged': '{n} Punkte zusammengeführt', 'chg.split': '{n} Punkte getrennt', 'chg.removedFaces': '{n} Dreiecke entfernt', 'chg.addedFaces': '{n} Dreiecke hinzugefügt', 'chg.flipped': '{n} Dreiecke umgedreht', 'chg.holesFilled': '{n} Löcher gefüllt',
  'chg.holesUnfilled': '{n} Löcher nicht gefüllt', 'chg.shellsRemoved': '{n} Schalen entfernt', 'chg.removedVertices': '{n} unbenutzte Punkte entfernt', 'chg.moved': '{n} Punkte verschoben', 'chg.conflicts': '{n} Kanten liessen sich nicht einheitlich orientieren',
  'chg.merged.one': '1 Punkt zusammengeführt', 'chg.split.one': '1 Punkt getrennt', 'chg.removedFaces.one': '1 Dreieck entfernt', 'chg.addedFaces.one': '1 Dreieck hinzugefügt', 'chg.flipped.one': '1 Dreieck umgedreht', 'chg.holesFilled.one': '1 Loch gefüllt',
  'chg.holesUnfilled.one': '1 Loch nicht gefüllt', 'chg.shellsRemoved.one': '1 Schale entfernt', 'chg.removedVertices.one': '1 unbenutzter Punkt entfernt', 'chg.moved.one': '1 Punkt verschoben', 'chg.conflicts.one': '1 Kante liess sich nicht einheitlich orientieren',
  counts: '{v} Punkte, {f} Dreiecke', countsChange: 'Dreiecke {a} → {b}, Punkte {c} → {d}', unfilledHoles: 'Nicht gefüllte Löcher', 'reason.too_large': 'grösser als die Grenze', 'reason.non_simple_loop': 'Rand berührt sich selbst',
  'reason.open_chain': 'Rand schliesst nicht', 'reason.no_valid_triangulation': 'keine gültige Triangulierung', 'reason.ear_clipping_failed': 'Triangulierung fehlgeschlagen', 'reason.too_few_edges': 'weniger als drei Kanten', undoHint: 'Jeder Schritt lässt sich rückgängig machen (Ctrl+Z).',
  'note.non_orientable': 'Einige Schalen lassen sich nicht einheitlich orientieren (Möbius-artig).', 'note.faces_removed_on_nonmanifold_edges': 'Dreiecke an Kanten mit mehr als zwei Dreiecken wurden entfernt.', 'note.target_not_reached': 'Ziel nicht erreicht: weitere Schritte würden die Form beschädigen.',
  'note.would_remove_everything': 'Nichts entfernt: alle Schalen hätten gepasst.', 'note.degenerate_removed_without_neighbor': 'Einige Splitter hatten keinen brauchbaren Nachbarn und wurden entfernt.', 'note.normals_recomputed': 'Punktnormalen neu berechnet.', 'note.invalid_edge_length': 'Ungültige Kantenlänge.', 'note.face_limit_reached': 'An der Dreiecksgrenze abgebrochen.',
  simplify: 'Vereinfachen (Quadrikfehler)', targetFaces: 'Ziel-Dreiecke', ratio: 'Verhältnis', maxError: 'Max. Fehler', simplifyHint: 'Kantenkollaps mit Quadrikfehlermetrik; Ränder bleiben erhalten.', simplifyDone: '{a} → {b} Dreiecke, grösster Fehler {e}',
  remesh: 'Isotrop neu vernetzen', edgeLength: 'Ziel-Kantenlänge', iterations: 'Durchgänge', featureAngle: 'Kantenwinkel (°)', remeshHint: 'Teilen, Zusammenziehen, Kippen und Glätten auf die Ziellänge; Kanten schärfer als der Kantenwinkel bleiben erhalten.',
  smooth: 'Glätten (Taubin)', lambda: 'λ', mu: 'μ', smoothHint: 'Zweistufige Laplace-Glättung, die das Netz nicht wie einfache Laplace-Glättung schrumpfen lässt. Randpunkte bleiben fest.',
  booleans: 'Boolesche Operation', booleanA: 'A (ausgewählt)', booleanB: 'B', 'bool.union': 'Vereinigung', 'bool.difference': 'Differenz A − B', 'bool.intersection': 'Schnittmenge', booleanHint: 'Beide Netze müssen geschlossen, mannigfaltig und nach aussen orientiert sein. Bibliothek: boolmesh (Manifold-Algorithmus in Rust).', booleanDone: '{n} in {ms} erstellt',
  icp: 'ICP-Ausrichtung', icpSource: 'Verschieben (ausgewählt)', icpTarget: 'Auf', icpHint: 'Iterative Closest Point: verschiebt das ausgewählte Netz starr auf die Zieloberfläche.', icpDone: 'RMS {a} → {b} nach {n} Durchgängen', icpRms: 'RMS-Fehler', icpIterations: 'Durchgänge', icpNotConverged: 'nicht konvergiert',
  noOtherObject: 'Zuerst ein zweites Objekt hinzufügen', measurements: 'Messungen', noMeasures: 'Noch keine Messungen. Ein Werkzeug in der Werkzeugleiste wählen.', clearAll: 'Alle löschen', 'm.distance': 'Abstand', 'm.angle': 'Winkel', 'm.edge': 'Kante', 'm.thickness': 'Wand', 'col.type': 'Art', 'col.value': 'Wert', 'col.object': 'Objekt',
  dxdydz: 'ΔX / ΔY / ΔZ', noHitBehind: 'Hinter diesem Punkt wurde keine gegenüberliegende Wand gefunden', section: 'Schnitt', sectionOn: 'Schnitt zeigen', axis: 'Ebenennormale', position: 'Position', sectionArea: 'Fläche', sectionPerimeter: 'Umfang', sectionLoops: 'Konturen', sectionOpen: '{n} offene Ketten: Netz ist hier nicht geschlossen',
  overhang: 'Überhang', overhangAngle: 'Winkel zur Senkrechten (°)', overhangResult: '{n} Dreiecke, {a} ({p} % der Oberfläche)', overhangHint: 'Nach unten gerichtete Flächen, flacher als der Winkel; Flächen auf dem Bett zählen nicht.', bedFaces: 'Auf dem Bett: {n} Dreiecke',
  printCheck: 'Druckbarkeitsprüfung', printHint: 'Heuristische Prüfungen für FDM-/SLA-Druck. Mit ~ markierte Ergebnisse sind Schätzungen und können Probleme übersehen oder überbewerten.', minWall: 'Min. Wand (mm)', minFeature: 'Min. Detail (mm)', buildVolume: 'Bauraum X / Y / Z (mm)', maxOverhang: 'Max. Überhang (% der Fläche)',
  runCheck: 'Prüfen', saveDefaults: 'Als Standard speichern', verdict: 'Ergebnis', 'verdict.ok': 'Keine Probleme gefunden', 'verdict.warn': 'Druckbar mit Warnungen', 'verdict.fail': 'So nicht druckbar',
  'status.ok': 'OK', 'status.warn': 'Warnung', 'status.fail': 'Problem', 'status.unavailable': 'Nicht verfügbar', heuristicMark: '~ heuristisch',
  'pc.watertight': 'Wasserdicht', 'pc.orientation': 'Normalen orientiert', 'pc.self_intersections': 'Selbstdurchdringungen', 'pc.degenerate': 'Entartet oder doppelt', 'pc.min_wall': 'Minimale Wand', 'pc.min_feature': 'Kleine Details',
  'pc.overhang': 'Überhangfläche', 'pc.build_volume': 'Passt in den Bauraum', 'pc.on_bed': 'Liegt auf dem Bett (Z min)', check: 'Prüfung', status: 'Status', valueLimit: 'Wert / Grenze',
  sbObjects: '{n} Objekte', 'sbObjects.one': '1 Objekt', sbTriangles: '{n} Dreiecke', sbRender: 'Bild {ms}', sbData: 'Daten: {p}', sbSelected: 'Ausgewählt: {n}', working: 'In Arbeit…', lastOp: '{op}: {ms}',
  removeTitle: '{n} entfernen?', removeBody: 'Das Objekt wird aus dem Arbeitsbereich entfernt. Dateien auf dem Datenträger bleiben unverändert. Dies lässt sich nicht rückgängig machen.', removed: '{n} entfernt', duplicate: 'Duplizieren', rename: 'Umbenennen', properties: 'Eigenschaften',
  opened: '{n} geöffnet', 'opened.many': '{n} Objekte geöffnet', loadMs: 'gelesen in {ms}', failed: 'Aktion fehlgeschlagen', desktopOnly: 'Dateidialoge gibt es nur in der Desktop-App. Bitte den Pfad eintippen.',
  legend: 'Hervorgehoben', hideHighlights: 'Hervorhebungen entfernen', backfaceNote: 'Orange: Rückseite von Dreiecken (Löcher oder umgedrehte Normalen)', resizeTree: 'Objektliste in der Breite ändern', resizeInspector: 'Inspektor in der Breite ändern', moveTo: 'X / Y / Z',
  'err.io': 'Dateifehler: {message}', 'err.parse': 'Die {format}-Datei konnte nicht gelesen werden: {message}', 'err.index_out_of_range': 'Ungültige Datei: {message}', 'err.too_large': 'Datei ist grösser als die Grenze von {limit} Byte',
  'err.too_many_triangles': 'Zu viele Dreiecke (Grenze {limit})', 'err.too_many_vertices': 'Zu viele Punkte (Grenze {limit})', 'err.unknown_format': 'Unbekanntes Format. Unterstützt: STL, OBJ, PLY, 3MF', 'err.no_object': 'Das Objekt existiert nicht mehr',
  'err.boolean_needs_closed': 'Boolesche Operationen brauchen geschlossene, mannigfaltige Netze: zuerst {operand} automatisch reparieren', 'err.boolean_needs_outward': 'Die Normalen von {operand} zeigen nach innen: zuerst «Normalen nach aussen richten»', 'err.boolean_failed': 'Boolesche Operation fehlgeschlagen: {message}',
  'err.bad_args': 'Ungültige Eingabe: {message}', 'err.bad_unit': 'Unbekannte Einheit', 'err.bad_name': 'Der Name muss 1 bis 200 Zeichen lang sein', 'err.no_folder': 'Zielordner existiert nicht: {path}', 'err.nothing_to_undo': 'Nichts rückgängig zu machen oder zu wiederholen',
  'err.bad_edge_length': 'Kantenlänge für dieses Netz ausserhalb des Bereichs (Minimum etwa {min})', 'err.icp_failed': 'ICP braucht Punkte im verschobenen Netz und Dreiecke im Ziel', 'err.unreachable': 'Dienst nicht erreichbar', 'err.desktop_only': 'Nur in der Desktop-App verfügbar', 'err.nothing_to_export': 'Nichts zu exportieren',
  'warn.polygons_triangulated': '{n} Vielecke trianguliert', 'warn.stored_normal_disagrees': '{n} gespeicherte Normalen widersprechen der Orientierung', 'warn.lines_ignored': '{n} nicht unterstützte Zeilen ignoriert', 'warn.normals_recomputed': '{n} Punktnormalen ignoriert (neu berechnet)',
  'warn.texcoords_ignored': '{n} Texturkoordinaten ignoriert', 'warn.trailing_bytes': '{n} zusätzliche Byte nach dem letzten Dreieck', 'warn.non_finite_skipped': '{n} Dreiecke mit ungültigen Zahlen übersprungen', 'warn.no_faces': 'Datei enthält keine Flächen',
  'warn.faces_with_fewer_than_3_vertices': '{n} Flächen mit weniger als 3 Punkten übersprungen', 'warn.other_elements_skipped': '{n} andere Elemente übersprungen', 'warn.unknown_unit': 'Unbekannte Einheit; Millimeter angenommen', 'warn.unexpected_namespace': 'Unerwarteter XML-Namensraum',
  'warn.required_extensions_ignored': '{n} benötigte 3MF-Erweiterungen nicht unterstützt (Geometrie trotzdem gelesen)', 'warn.no_build_items': 'Keine Build-Einträge: alle Netzobjekte importiert', 'warn.non_model_objects': '{n} Stütz- oder andere Objekte als Netze importiert',
  'note.unknown_operation': 'Unbekannte Operation.', 'note.open_shells_skipped': '{n} offene Schalen übersprungen (Ausrichtung braucht geschlossene Schalen).', 'note.collapses': '{n} Kanten zusammengezogen', 'note.splits': '{n} Kanten geteilt', 'note.flips': '{n} Kanten gedreht', 'err.internal': 'Interner Fehler: {message}', 'err.non_finite': 'Ungültige Zahl in der Eingabe', 'err.unknown_command': 'Unbekannter Befehl: {message}',
  split: 'Teilen', splitPlane: 'Ebene zeigen', splitHint: 'Schneidet ein geschlossenes Netz mit einer Ebene in zwei geschlossene Teile. «Rückgängig» holt das Original zurück.', splitRun: 'Teilen', splitFit: 'Passend für meinen Drucker…',
  axisFree: 'Frei', direction: 'Richtung X / Y / Z', pins: 'Stifte und passende Löcher', pinCount: 'Stifte pro Schnitt', pinDiameter: 'Durchmesser', pinLength: 'Länge', pinClearance: 'Spiel pro Seite',
  planSize: 'Grösse {s} mm, Bauraum {b} mm', planFits: 'Das Objekt passt bereits. Kein Schnitt nötig.', planCuts: '{n} Teile mit {c} Schnitten', planShow: 'Diese Ebene zeigen', planRun: 'In {n} Teile schneiden',
  splitDone: '{n} geschlossene Teile, Volumenabweichung {d} %.', pinsDone: '{n} Stifte mit Löchern.', 'pinsDone.one': '1 Stift mit Loch.', pinsFewer: 'Nur {a} von {b} Stiften hatten Platz.', arrange: 'Auf dem Druckbett anordnen',
  arrangeHint: 'Legt die sichtbaren Objekte ohne Überlappung nebeneinander aufs Bett. Die Bettmitte liegt bei X/Y 0.', arrangeRun: 'Anordnen', copies: 'Anzahl', gap: 'Abstand zwischen Objekten', mayTurn: 'Darf um 90° gedreht werden',
  noVisible: 'Kein sichtbares Objekt', arrangeDone: '{a} von {b} platziert', leftTooLarge: '{n}: grösser als der Bauraum', leftNoRoom: '{n}: kein Platz für {m} von {c}', leftBeside: 'Was gar keinen Platz hat, liegt neben dem Bett.',
  material: 'Material (Schätzung)', materialHint: 'Volumen mal Dichte. «Mit Füllung» ist eine grobe Schätzung aus Wand und Füllung, ohne Stützen und Abfall.', materialKind: 'Material', materialOwn: 'Eigener Wert', density: 'Dichte',
  infill: 'Füllung', shellWall: 'Wandstärke', solidG: 'Massiv g', printedG: 'Mit Füllung g', total: 'Total', materialOpen: '{n} Objekte sind nicht geschlossen und zählen nicht mit. Zuerst reparieren.',
  'materialOpen.one': '1 Objekt ist nicht geschlossen und zählt nicht mit. Zuerst reparieren.', 'op.split': 'Teilen', 'op.arrange': 'Auf dem Druckbett anordnen', 'stage.split': 'Teilen',
  'err.split_failed': 'Das Netz lässt sich hier nicht sauber schneiden. Nichts wurde geändert. Die Ebene etwas verschieben oder zuerst automatisch reparieren.',
  'err.split_needs_closed': 'Teilen braucht ein geschlossenes, mannigfaltiges Netz. Zuerst automatisch reparieren.', 'err.split_needs_outward': 'Die Normalen zeigen nach innen. Zuerst «Normalen nach aussen richten».',
  'err.plane_misses': 'Die Ebene schneidet das Objekt nicht.', 'err.bad_pins': 'Die Werte für die Stifte sind ungültig.',
  'err.pins_no_room': 'Für einen Stift dieser Grösse ist am Schnitt kein Platz. Nichts wurde geändert. Einen dünneren oder kürzeren Stift wählen.',
  'err.pins_failed': 'Die Stifte liessen sich nicht sauber anfügen. Nichts wurde geändert. Andere Werte wählen oder ohne Stifte teilen.', 'err.pins_too_long': 'Die Stifte sind zu lang für diese Teile.',
  'err.too_many_parts': 'Es wären mehr als {limit} Teile nötig.', 'err.already_fits': 'Das Objekt passt bereits.', 'err.too_many_copies': 'Zu viele Objekte (Grenze {limit}).',
  'err.undo_later_first': '«{name}» wurde später geändert. Zuerst das rückgängig machen oder wiederholen.',
  'stage.read': 'Lesen', 'stage.analyze': 'Analysieren', progress: '{s} {p} %',
};

export const dicts = { en, de };
export type Lang = keyof typeof dicts;
export type Key = keyof typeof en;
export type Tr = (k: Key, v?: Record<string, string | number>) => string;

export function initialLang(): Lang {
  const saved = localStorage.getItem('openmesh3d.lang');
  if (saved === 'de' || saved === 'en') return saved;
  return navigator.language?.toLowerCase().startsWith('de') ? 'de' : 'en';
}

export function has(k: string): k is Key {
  return k in en;
}

export function translate(lang: Lang, k: Key, v?: Record<string, string | number>): string {
  const one = `${k}.one`;
  const key = v && String(v.n) === '1' && has(one) ? one : k;
  let s: string = dicts[lang][key] ?? en[key] ?? key;
  if (v) for (const [a, b] of Object.entries(v)) s = s.replaceAll(`{${a}}`, String(b));
  return s;
}

export function translateError(lang: Lang, e: Pick<ApiError, 'code' | 'message' | 'params'>, locale: Locale): string {
  const key = `err.${e.code}`;
  if (!has(key)) return e.message;
  const v: Record<string, string | number> = { message: e.message, path: '', operand: '', format: '', min: '', limit: '' };
  for (const [k, x] of Object.entries(e.params ?? {})) {
    if (typeof x === 'number') v[k] = k === 'line' ? String(x) : fmtNumber(x, locale, 0, 4);
    else if (typeof x === 'string') v[k] = k === 'format' ? x.toUpperCase() : x;
  }
  return translate(lang, key, v);
}
