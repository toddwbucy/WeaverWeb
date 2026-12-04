The board is the Loop page's middle region, where the operator sees the loop as objects drawn between what was declared. It is redrawn from DeclareDiagram for the design of 2026-12-02 by act J1. This component is its frame and its vocabulary. Act J2 draws it on the served Loop page, read only: the server draws the board, and the script `board.js` pans, zooms and selects. Drawing and moving objects are act J3.

**The frame.** `.board` holds a bar and a view.

- The bar (`.board-bar`) holds the view's own controls, each a real button with its word: zoom out, the zoom in `id`, zoom in, fit. Nothing floats over the drawing.
- The view (`.board-view`) is the one region of the page that pans and zooms:
  - Pan and zoom are the drawing's `viewBox`, moved by the script, so the dot grid (`.grid-dot`, a pattern inside the drawing) moves with the drawing.
  - The view keeps the pointer's drag, the wheel and a pinch, so the page around it neither scrolls nor zooms. The stylesheet takes touch's drag and pinch from the browser (`touch-action: none`, `overscroll-behavior: contain`). The script takes the wheel, cancelling its default inside the view.
  - The view takes the focus, and the script gives the keyboard its pan and zoom there.
  - `.panning` is the view while a drag is held.

**The vocabulary** is `svg.flow`, one set of rules for the board and the pieces box's swatches:

- **A staged part** (`.part`, `.part-bar`) is a box with double side bars: the outer edge and a bar inside it, on each side. It carries its name and a line in `id` and `dim`.
- **State** (`.state`, `.state-rim`) is a cylinder, with its name.
- **An object** (`.object`) is one line from end to end with its flow symbol on it:
  - Its legs (`.leg`) are the line, the last with an arrow.
  - Its symbol (`.symbol`) is one of three: process, a box; decision, a diamond; in or out, a parallelogram.
  - Its name is in `id`.
  - The object is one piece of Python with one test and one hash. It is selected as one: legs, symbol and arrow together.
  - A wide transparent stroke (`.hit`) lets the pointer take the line, and not only the symbol.
- **A decision's if** stays in the object's own Python (the ruling of 2026-12-02). The diamond marks an object whose Python branches, and nothing on the board skips a later object.
- **The loop's frame** (`.loop-frame`, act J2) is the loop itself, drawn round its parts and objects with its name, `the loop`, in `label` at its top left. The gate is a staged part across the frame's left edge, the door: every agent has one. The decoder and state sit inside the frame.
- **The trace** (`.trace`) is a line along the frame's foot, named `trace: every event, in order` in `id` and `dim`: the harness writes every event there, and what state holds is teed off it.
- **The harness's own work** (`.harness`) is a thin dotted line, never an object: the stored prompt brought to the front at load, from state to the decoder, and state teed off the trace. Each carries its words in `id` and `dim`.
- **An object on a served board is a link** (`a.object`), its address the page's own with the object named in a query member, so a click selects it with no script and the page answers with that object's panel. The link carries the object's class, so hover, selected, focus and untested read as on a `g`.
- **The folded library box** (`.library`, `.library-inner`) has a double border all round. It is a static style only, since library loops are not in January.

The states, each told by more than hue:

- **Hover** takes the line and the symbol to `fg`.
- **Selected** (`.object.selected`) takes them to the accent at 2px, the symbol filled `accent-soft`, the arrow too (`.arrow.selected`, a marker of its own). The right column's panel shows the selected object.
- **Focus** is the focus ring, 2px, offset 2px, on the object.
- **Untested** (`.object.untested`) dashes the legs and sets `test not passed` beside the object in `hold`. An object's test must pass before the object is assembled (the ruling of 2026-12-02).

Every color is a token. The board draws in both themes, Dark and Light, as the rest of the grammar does.

What the Declare diagram drew that the board does not draw yet (the diagram's preview and rules left the tree on 2026-12-04, its screen retired on 2026-11-28): the agent's edge, its two sockets, the connectors outside it, and a wire the contracts refuse. Those stay in DeclareDiagram's preview until an act places them on the board.

The parts, the objects and the model's name in the preview are sample data. The sample is the bare loop's in and out, with two more objects to show every symbol and state, and the folded library box as a style proof; the Loop page draws no library box in January. It is not the shape of any box or the default loop's content.
