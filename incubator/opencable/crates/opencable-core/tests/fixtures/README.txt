Synthetic fixtures written by hand for the OpenCable tests. They are not exports of any
BIM authoring tool and contain no third-party data.

sample-mm.ifc: IFC4 subset in millimetres with a rotated building placement, a storey at
3000 mm, a tray segment with an Axis polyline, a ladder segment with an extruded rectangle
(kind from IfcCableCarrierSegmentType), a conduit starting in the middle of the tray
(T-junction), a fitting, a distribution board in a space, an outlet, one IfcCableSegment
and one segment with a mapped item that OpenCable does not read.

project-v1.json: the synthetic sample project, saved by the first OpenCable version (format 1)
after pulling two cables, connecting one, typing a drum for two and adding an extra reserve.
