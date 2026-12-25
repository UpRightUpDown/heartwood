// Draws a body with WebGL, turns the view, and tells the page where the hole is dragged.

const FACES = {
  vertex: `#version 300 es
    in vec3 position;
    in vec3 normal;
    in uint face;
    in float wall;
    uniform mat4 camera;
    uniform highp uint selected;
    uniform float held;
    out vec3 n;
    flat out vec3 paint;
    void main() {
      gl_Position = camera * vec4(position, 1.0);
      n = normal;
      vec3 steel = vec3(0.66, 0.71, 0.73);
      vec3 marked = vec3(0.13, 0.27, 0.70);
      vec3 chosen = vec3(0.86, 0.55, 0.16);
      paint = face == selected ? chosen : mix(steel, marked, wall * (0.75 + 0.25 * held));
    }`,
  fragment: `#version 300 es
    precision highp float;
    in vec3 n;
    flat in vec3 paint;
    uniform vec3 key, fill;
    out vec4 colour;
    void main() {
      vec3 m = normalize(n);
      // Light that wraps around, so that a round face has no hard border of shade.
      float light = pow(0.5 + 0.5 * dot(m, key), 1.5) + 0.12 * (0.5 + 0.5 * dot(m, fill));
      colour = vec4(paint * (0.36 + 0.8 * light), 1.0);
    }`,
};
// WebGL draws its own lines one pixel wide at most, and not on every machine
// without gaps. So each piece of an edge is a thin rectangle of two triangles.
const LINES = {
  vertex: `#version 300 es
    in vec3 start, end;
    uniform mat4 camera;
    uniform vec2 picture;
    uniform float thick, lift;
    void main() {
      vec4 a = camera * vec4(start, 1.0), b = camera * vec4(end, 1.0);
      vec2 way = (b.xy - a.xy) * picture;
      way = length(way) > 1e-6 ? normalize(way) : vec2(1.0, 0.0);
      vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1);
      gl_Position = mix(a, b, corner.x);
      gl_Position.xy += (corner.y - 0.5) * thick * vec2(-way.y, way.x) / picture;
      gl_Position.z -= lift;
    }`,
  fragment: `#version 300 es
    precision highp float;
    out vec4 colour;
    void main() {
      colour = vec4(0.09, 0.15, 0.17, 1.0);
    }`,
};
const NONE = 0xffffffff;

const along = (a, k, b) => a.map((x, i) => x + k * b[i]);

export class View {
  #gl;
  #canvas;
  #faces;
  #lines;
  #part = null;
  #waiting = false;
  #yaw = -1.25;
  #pitch = 0.85;
  #zoom = 1;
  #centre = [0, 0, 0];
  #radius = 1;
  #selected = NONE;
  #held = false;

  /**
   * `handle()` gives the circle that can be dragged, as a centre and a radius across z.
   * `move(point)` hears where its centre should be, and `choose(ray)` of a click elsewhere.
   */
  constructor(canvas, page) {
    this.#canvas = canvas;
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: true });
    if (!gl) throw new Error("this browser has no WebGL 2");
    this.#gl = gl;
    this.#faces = this.#program(FACES);
    this.#lines = this.#program(LINES);
    gl.enable(gl.DEPTH_TEST);
    // Edges lie in their faces, so steep faces step back a little.
    gl.enable(gl.POLYGON_OFFSET_FILL);
    gl.polygonOffset(1, 1);
    new ResizeObserver(() => this.#redraw()).observe(canvas);
    this.#listen(page);
  }

  /** Sets the ball that fills the picture. */
  look(centre, radius) {
    [this.#centre, this.#radius] = [centre, radius];
  }

  /** Shows a body: its `mesh`, its `lines`, and the numbers of the faces to paint. */
  show(mesh, lines, walls) {
    const gl = this.#gl;
    this.#part?.forget();
    const buffers = [];
    const buffer = (kind, data) => {
      const b = gl.createBuffer();
      gl.bindBuffer(kind, b);
      gl.bufferData(kind, data, gl.STATIC_DRAW);
      buffers.push(b);
    };
    const attribute = (program, name) => {
      const at = gl.getAttribLocation(program, name);
      gl.enableVertexAttribArray(at);
      return at;
    };
    const place = (name, data) => {
      buffer(gl.ARRAY_BUFFER, data);
      const at = attribute(this.#faces, name);
      if (data instanceof Uint32Array) gl.vertexAttribIPointer(at, 1, gl.UNSIGNED_INT, 0, 0);
      else gl.vertexAttribPointer(at, 3, gl.FLOAT, false, 0, 0);
    };
    const faces = gl.createVertexArray();
    gl.bindVertexArray(faces);
    place("position", mesh.positions);
    place("normal", mesh.normals);
    place("face", mesh.faces);
    const painted = new Set(walls);
    const wall = Uint8Array.from(mesh.faces, (face) => Number(painted.has(face)));
    buffer(gl.ARRAY_BUFFER, wall);
    gl.vertexAttribPointer(attribute(this.#faces, "wall"), 1, gl.UNSIGNED_BYTE, false, 0, 0);
    buffer(gl.ELEMENT_ARRAY_BUFFER, mesh.indices);
    const edges = gl.createVertexArray();
    gl.bindVertexArray(edges);
    buffer(gl.ARRAY_BUFFER, lines);
    ["start", "end"].forEach((name, i) => {
      const at = attribute(this.#lines, name);
      gl.vertexAttribPointer(at, 3, gl.FLOAT, false, 24, 12 * i);
      gl.vertexAttribDivisor(at, 1);
    });
    this.#part = {
      draw: (what) => {
        gl.bindVertexArray(what === "faces" ? faces : edges);
        if (what === "lines") gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, lines.length / 6);
        else gl.drawElements(gl.TRIANGLES, mesh.indices.length, gl.UNSIGNED_INT, 0);
      },
      forget: () => {
        buffers.forEach((b) => gl.deleteBuffer(b));
        [faces, edges].forEach((v) => gl.deleteVertexArray(v));
      },
    };
    this.#redraw();
  }

  /** Paints a face, or none for null. */
  select(face) {
    this.#selected = face ?? NONE;
    this.#redraw();
  }

  #program({ vertex, fragment }) {
    const gl = this.#gl;
    const program = gl.createProgram();
    for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      throw new Error(gl.getProgramInfoLog(program));
    }
    return program;
  }

  /** Directions of the view: right, up, and into the picture. */
  #axes() {
    const [sy, cy] = [Math.sin(this.#yaw), Math.cos(this.#yaw)];
    const [sp, cp] = [Math.sin(this.#pitch), Math.cos(this.#pitch)];
    return [
      [-sy, cy, 0],
      [-sp * cy, -sp * sy, cp],
      [-cp * cy, -cp * sy, -sp],
    ];
  }

  /** Half the width and height of the picture, in millimetres. */
  #half() {
    const { clientWidth: w, clientHeight: h } = this.#canvas;
    const k = (1.12 * this.#radius) / this.#zoom / Math.min(w, h);
    return [k * w, k * h];
  }

  #redraw() {
    if (this.#waiting) return;
    this.#waiting = true;
    requestAnimationFrame(() => {
      this.#waiting = false;
      this.#draw();
    });
  }

  #draw() {
    const [gl, canvas] = [this.#gl, this.#canvas];
    const [w, h] = [canvas.clientWidth, canvas.clientHeight].map((x) =>
      Math.round(x * devicePixelRatio),
    );
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    gl.viewport(0, 0, w, h);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (!this.#part || !w || !h) return;

    const [right, up, into] = this.#axes();
    const [x, y] = this.#half();
    const rows = [along([0, 0, 0], 1 / x, right), along([0, 0, 0], 1 / y, up)];
    rows.push(along([0, 0, 0], 1 / (2 * this.#radius), into));
    const shift = rows.map((r) => -r.reduce((sum, a, i) => sum + a * this.#centre[i], 0));
    const camera = [0, 1, 2].flatMap((j) => [...rows.map((r) => r[j]), 0]).concat(shift, 1);

    for (const program of [this.#faces, this.#lines]) {
      gl.useProgram(program);
      gl.uniformMatrix4fv(gl.getUniformLocation(program, "camera"), false, camera);
    }
    gl.useProgram(this.#faces);
    // The lamps move with the viewer: one over the left shoulder, a weak one below.
    const lamp = (r, u) => {
      const v = along(along(into.map((a) => -a), r, right), u, up);
      return v.map((a) => a / Math.hypot(...v));
    };
    gl.uniform3fv(gl.getUniformLocation(this.#faces, "key"), lamp(-0.7, 0.9));
    gl.uniform3fv(gl.getUniformLocation(this.#faces, "fill"), lamp(1.4, -0.5));
    gl.uniform1ui(gl.getUniformLocation(this.#faces, "selected"), this.#selected);
    gl.uniform1f(gl.getUniformLocation(this.#faces, "held"), Number(this.#held));
    gl.enable(gl.CULL_FACE);
    this.#part.draw("faces");
    gl.disable(gl.CULL_FACE);
    gl.useProgram(this.#lines);
    gl.uniform2f(gl.getUniformLocation(this.#lines, "picture"), w / 2, h / 2);
    gl.uniform1f(gl.getUniformLocation(this.#lines, "thick"), 1.25 * devicePixelRatio);
    // The edges come forward by the depth of three pixels.
    gl.uniform1f(gl.getUniformLocation(this.#lines, "lift"), (3 * x) / w / this.#radius);
    this.#part.draw("lines");
  }

  /** The ray that goes into the picture under the pointer. */
  #ray(event) {
    const box = this.#canvas.getBoundingClientRect();
    const [x, y] = this.#half();
    const [right, up, into] = this.#axes();
    const across = (2 * (event.clientX - box.left)) / box.width - 1;
    const upwards = 1 - (2 * (event.clientY - box.top)) / box.height;
    let origin = along(this.#centre, across * x, right);
    origin = along(origin, upwards * y, up);
    return [along(origin, -2 * this.#radius, into), into];
  }

  #turn(dx, dy) {
    this.#yaw -= dx;
    this.#pitch = Math.max(-1.57, Math.min(1.57, this.#pitch + dy));
    this.#redraw();
  }

  #scale(factor) {
    this.#zoom = Math.max(0.5, Math.min(20, this.#zoom * factor));
    this.#redraw();
  }

  /** Where the ray under the pointer meets the plane of the handle, from its centre. */
  #reach(event, { handle }) {
    const { centre, radius } = handle();
    const [origin, into] = this.#ray(event);
    // From the side the plane is a line, and then nothing can be dragged in it.
    if (Math.abs(into[2]) < 0.05) return null;
    const point = along(origin, (centre[2] - origin[2]) / into[2], into);
    const from = [point[0] - centre[0], point[1] - centre[1]];
    return { point, from, inside: Math.hypot(...from) <= radius };
  }

  #listen(page) {
    const canvas = this.#canvas;
    /** Where each finger or button was last. */
    const down = new Map();
    let moved = 0;
    /** From the centre of the hole to the pointer that drags it, or null. */
    let grip = null;
    const apart = () => {
      const [a, b] = [...down.values()];
      return Math.hypot(a.x - b.x, a.y - b.y);
    };
    const hold = (held) => {
      canvas.style.cursor = held ? "move" : "";
      if (held === this.#held) return;
      this.#held = held;
      this.#redraw();
    };
    canvas.addEventListener("pointerdown", (e) => {
      if (!down.size) {
        moved = 0;
        const reach = this.#reach(e, page);
        grip = reach?.inside ? reach.from : null;
      } else {
        // Two fingers zoom.
        grip = null;
      }
      hold(Boolean(grip));
      down.set(e.pointerId, { x: e.clientX, y: e.clientY });
      canvas.setPointerCapture(e.pointerId);
    });
    canvas.addEventListener("pointermove", (e) => {
      const last = down.get(e.pointerId);
      if (!last) return hold(Boolean(this.#reach(e, page)?.inside));
      const before = down.size === 2 ? apart() : 0;
      const [dx, dy] = [e.clientX - last.x, e.clientY - last.y];
      down.set(e.pointerId, { x: e.clientX, y: e.clientY });
      moved += Math.abs(dx) + Math.abs(dy);
      if (before) this.#scale(apart() / before);
      else if (moved <= 4) return;
      else if (grip) {
        const reach = this.#reach(e, page);
        if (reach) page.move([reach.point[0] - grip[0], reach.point[1] - grip[1]]);
      } else this.#turn(dx * 0.008, dy * 0.008);
    });
    canvas.addEventListener("pointerup", (e) => {
      if (down.delete(e.pointerId) && !down.size && moved <= 4) page.choose(this.#ray(e));
    });
    canvas.addEventListener("pointercancel", (e) => down.delete(e.pointerId));
    canvas.addEventListener("pointerleave", () => down.size || hold(false));
    canvas.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        this.#scale(Math.exp(-e.deltaY * 0.0012));
      },
      { passive: false },
    );
    const shift = (dx, dy) => {
      const [x, y] = page.handle().centre;
      page.move([x + dx, y + dy]);
    };
    const keys = {
      ArrowLeft: (hole) => (hole ? shift(-1, 0) : this.#turn(-0.12, 0)),
      ArrowRight: (hole) => (hole ? shift(1, 0) : this.#turn(0.12, 0)),
      ArrowUp: (hole) => (hole ? shift(0, 1) : this.#turn(0, -0.12)),
      ArrowDown: (hole) => (hole ? shift(0, -1) : this.#turn(0, 0.12)),
      "+": () => this.#scale(1.15),
      "=": () => this.#scale(1.15),
      "-": () => this.#scale(1 / 1.15),
      Escape: () => page.choose(null),
    };
    canvas.addEventListener("keydown", (e) => {
      if (!keys[e.key] || e.ctrlKey || e.metaKey || e.altKey) return;
      e.preventDefault();
      keys[e.key](e.shiftKey);
    });
  }
}
