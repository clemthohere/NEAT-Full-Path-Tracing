// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
/* What texture filtering and sharpness do, on a street that the launcher draws itself: the graphics card filters it with the very levels that are
 * chosen. It draws once for each change and never by itself. */

export interface Look {
  anisotropy: number
  /** Levels of detail that are added: below zero is sharper. */
  bias: number
}

const VERTEX = `
attribute vec2 at;
varying vec2 seen;
void main() { seen = at; gl_Position = vec4(at, 0.0, 1.0); }`

// A camera 1.5 m over the ground that looks along the street. The texture repeats every four metres.
const FRAGMENT = `
precision highp float;
varying vec2 seen;
uniform sampler2D ground;
uniform float wide, bias;
void main() {
  vec3 ray = normalize(vec3(seen.x * wide * 0.42, seen.y * 0.42 - 0.20, 1.0));
  float far = 1.5 / max(-ray.y, 0.0008);
  vec2 where = vec2(ray.x, ray.z) * far;
  vec3 color = texture2D(ground, where / 4.0, bias).rgb;
  gl_FragColor = vec4(mix(color, vec3(0.46, 0.52, 0.60), 1.0 - exp(-far * 0.006)), 1.0);
}`

function picture(): HTMLCanvasElement {
  const size = 1024
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = size
  const draw = canvas.getContext('2d')!
  draw.fillStyle = '#3a3b3f'
  draw.fillRect(0, 0, size, size)
  // Slabs, each a little other than the next, always the same.
  let seed = 7
  const chance = () => ((seed = (seed * 16807) % 2147483647) / 2147483647)
  const [across, along] = [8, 16]
  for (let y = 0; y < along; y++) {
    for (let x = -1; x < across; x++) {
      const light = 116 + chance() * 46
      draw.fillStyle = `rgb(${light + 8} ${light + 2} ${light - 8})`
      const [w, h] = [size / across, size / along]
      draw.fillRect(x * w + (y % 2) * w * 0.5 + 4, y * h + 4, w - 8, h - 8)
    }
  }
  for (let n = 0; n < 9000; n++) {
    draw.fillStyle = `rgb(20 20 24 / ${(chance() * 0.35).toFixed(2)})`
    draw.fillRect(chance() * size, chance() * size, 1 + chance() * 3, 1 + chance() * 3)
  }
  draw.fillStyle = '#e9e6da'
  draw.fillRect(size * 0.47, 0, size * 0.06, size * 0.6)
  return canvas
}

interface Stage {
  gl: WebGLRenderingContext
  wide: WebGLUniformLocation | null
  bias: WebGLUniformLocation | null
  filter: EXT_texture_filter_anisotropic | null
  most: number
}

let canvas: HTMLCanvasElement | undefined
let stage: Stage | null | undefined

function build(): Stage | null {
  canvas = document.createElement('canvas')
  const gl = canvas.getContext('webgl', { antialias: false, preserveDrawingBuffer: true, powerPreference: 'low-power' })
  if (!gl) return null
  const program = gl.createProgram()!
  for (const [kind, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const shader = gl.createShader(kind)!
    gl.shaderSource(shader, text)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null
  gl.useProgram(program)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  const at = gl.getAttribLocation(program, 'at')
  gl.enableVertexAttribArray(at)
  gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0)
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture())
  gl.generateMipmap(gl.TEXTURE_2D)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
  const filter = gl.getExtension('EXT_texture_filter_anisotropic')
  return {
    gl,
    wide: gl.getUniformLocation(program, 'wide'),
    bias: gl.getUniformLocation(program, 'bias'),
    filter,
    most: filter ? gl.getParameter(filter.MAX_TEXTURE_MAX_ANISOTROPY_EXT) : 1,
  }
}

/** Draws the street into `host`: left of `split` (0 to 1) as the console filters it, right of it as chosen. False where the PC cannot. */
export function drawPreview(host: HTMLElement, chosen: Look, split: number): boolean {
  if (stage === undefined) stage = build()
  if (!stage || !canvas || stage.gl.isContextLost()) {
    stage = undefined
    return false
  }
  if (canvas.parentElement !== host) host.prepend(canvas)
  const { gl, filter } = stage
  const dots = Math.min(2, window.devicePixelRatio || 1)
  const [w, h] = [Math.round(host.clientWidth * dots), Math.round(host.clientHeight * dots)]
  if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h]
  gl.viewport(0, 0, w, h)
  gl.uniform1f(stage.wide, w / Math.max(1, h))
  gl.enable(gl.SCISSOR_TEST)
  const at = Math.round(w * split)
  for (const [look, x, width] of [[{ anisotropy: 1, bias: 0 }, 0, at], [chosen, at, w - at]] as const) {
    if (filter) gl.texParameterf(gl.TEXTURE_2D, filter.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(stage.most, Math.max(1, look.anisotropy)))
    gl.uniform1f(stage.bias, look.bias)
    gl.scissor(x, 0, width, h)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }
  host.style.setProperty('--split', `${split * 100}%`)
  return true
}
