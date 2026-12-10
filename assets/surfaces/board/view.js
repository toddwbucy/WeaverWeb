// The board's view (Spec 6.3, act J2): the drawing's viewBox, its pan and
// its zoom, the zoom bounded as a share of the drawing's own size, and the
// zoom's readout. Pan and zoom move the viewBox, so the dot grid moves with
// the drawing.
// `board.js` builds one with the drawing and what to do once it is drawn,
// and reads the box through `box()`, since a zoom or a fit replaces it.

export const viewOf = (svg, drawn) => {
  const readout = document.querySelector(".board-bar .zoom");
  const given = svg.viewBox.baseVal;
  const home = { x: given.x, y: given.y, w: given.width, h: given.height };
  let box = { ...home };
  // The zoom's bounds, as a share of the drawing's own size.
  const LEAST = 0.25;
  const MOST = 4;

  const scale = () => home.w / box.w;

  const draw = () => {
    svg.setAttribute("viewBox", `${box.x} ${box.y} ${box.w} ${box.h}`);
    if (readout) readout.textContent = `${Math.round(scale() * 100)}%`;
    drawn();
  };

  // The drawing's units per pixel of the view, the larger of the two since
  // the drawing is fitted whole (`xMidYMid meet`).
  const unitsPerPixel = () => {
    const r = svg.getBoundingClientRect();
    return Math.max(box.w / r.width, box.h / r.height);
  };

  // A point of the view in the drawing's units.
  const inDrawing = (clientX, clientY) => {
    const m = svg.getScreenCTM();
    if (!m) return centre();
    const p = new DOMPoint(clientX, clientY).matrixTransform(m.inverse());
    return { x: p.x, y: p.y };
  };

  const centre = () => ({ x: box.x + box.w / 2, y: box.y + box.h / 2 });

  // Zoom by a factor about a point of the drawing, which stays where it is.
  const zoomAt = (factor, at) => {
    const s = Math.min(MOST, Math.max(LEAST, scale() * factor));
    const f = s / scale();
    box = {
      x: at.x - (at.x - box.x) / f,
      y: at.y - (at.y - box.y) / f,
      w: box.w / f,
      h: box.h / f,
    };
    draw();
  };

  const fit = () => {
    box = { ...home };
    draw();
  };

  const pan = (dx, dy) => {
    box.x += dx;
    box.y += dy;
    draw();
  };

  return { home, box: () => box, draw, unitsPerPixel, inDrawing, centre, zoomAt, fit, pan };
};
