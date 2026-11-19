/**
 * player/preview-blit-renderers.ts
 *
 * The two paint backends for the Program Monitor canvas, behind one
 * interface. Rust owns decode/render; this file owns "draw these RGBA8
 * bytes full-frame, letterboxed by the caller's uniforms".
 *
 * WHY TWO BACKENDS
 * ----------------
 * WebGPU is the target technology, and is used wherever it actually works.
 * Some drivers (notably outdated Intel UMD) accept `requestAdapter` and
 * `requestDevice`, then silently execute nothing — offscreen readbacks come
 * back all zeros. A capability probe runs once at mount: it renders a 4x4
 * clear into an offscreen texture and reads it back. If one non-zero byte
 * survives, the device is real; otherwise the WebGL2 backend (ANGLE/D3D11,
 * the same path that paints the rest of the page) is used instead.
 *
 * There is exactly one canvas and exactly one pipeline either way; the
 * backend is a local choice made by the hardware, never two paths drawing
 * at once.
 */

import {
	computeDestination,
	squarePixels,
	type DisplayMode,
} from "./preview-geometry";

export interface ViewportRefs {
	mode: DisplayMode;
	customScale: number;
	sequenceWidth: number;
	sequenceHeight: number;
}

/**
 * Normalized blit uniforms: [scale_x, scale_y, offset_x, offset_y].
 * The letterbox math is shared with the Rust mirror and the DOM overlays
 * (see `preview-geometry.ts`).
 */
export function computeBlitUniforms(
	canvas: HTMLCanvasElement,
	refs: ViewportRefs,
): Float32Array {
	const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
	const vw = Math.max(1, Math.floor(canvas.clientWidth * dpr));
	const vh = Math.max(1, Math.floor(canvas.clientHeight * dpr));
	const resolved = squarePixels(
		{ mode: refs.mode, customScale: refs.customScale, panX: 0, panY: 0 },
		refs.sequenceWidth,
		refs.sequenceHeight,
	);
	const viewport = computeDestination(vw, vh, resolved);
	return new Float32Array([
		vw > 0 ? viewport.destination.width / vw : 1,
		vh > 0 ? viewport.destination.height / vh : 1,
		vw > 0 ? viewport.destination.x / vw : 0,
		vh > 0 ? viewport.destination.y / vh : 0,
	]);
}

/**
 * Stage D diagnostic hook: reports the row-padding copy duration inside the
 * WebGPU upload. Null by default (one check on the hot path);Stage D wiring
 * sets it only while sampling is enabled. This never changes upload behavior.
 */
let paddingTimingSink: ((us: number) => void) | null = null;
export function setPaddingTimingSink(sink: ((us: number) => void) | null): void {
	paddingTimingSink = sink;
}

export interface BlitRenderer {
	readonly kind: "webgpu" | "webgl2";
	/** Size the canvas backing store to its CSS box × DPR (idempotent). */
	resize(): void;
	/** Upload a frame and present it. */
	upload(w: number, h: number, pixels: Uint8Array, uv: Float32Array): void;
	/** Redraw the last uploaded frame (display-mode change). */
	redraw(uv: Float32Array): void;
	/** Release GPU resources. Idempotent. */
	destroy(): void;
}

/* ------------------------------------------------------------------ */
/* WebGPU                                                              */
/* ------------------------------------------------------------------ */

const BLIT_WGSL = /* wgsl */ `
struct VertexOutput {
  @builtin(position) position: vec4f,
  @location(0) uv: vec2f,
};

@vertex
fn vs_main(@builtin(vertex_index) vertexIndex: u32) -> VertexOutput {
  var out: VertexOutput;
  let i = vertexIndex;
  let x = f32(i & 1u) * 4.0 - 1.0;
  let y = f32(i >> 1u) * 4.0 - 1.0;
  out.position = vec4f(x, y, 0.0, 1.0);
  out.uv = vec2f((x + 1.0) * 0.5, (1.0 - y) * 0.5);
  return out;
}

struct Uniforms {
  uv_scale: vec2f,
  uv_offset: vec2f,
};

@group(0) @binding(0) var t_frame: texture_2d<f32>;
@group(0) @binding(1) var s_frame: sampler;
@group(0) @binding(2) var<uniform> uniforms: Uniforms;

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4f {
  let media_uv = (in.uv - uniforms.uv_offset) / uniforms.uv_scale;
  if (media_uv.x < 0.0 || media_uv.x > 1.0 || media_uv.y < 0.0 || media_uv.y > 1.0) {
    return vec4f(0.0, 0.0, 0.0, 1.0);
  }
  return textureSample(t_frame, s_frame, media_uv);
}
`;

/** Row-aligned upload: WebGPU requires bytesPerRow % 256 == 0. */
function uploadPadded(
	device: GPUDevice,
	texture: GPUTexture,
	w: number,
	h: number,
	pixels: Uint8Array,
): void {
	const bytesPerRow = w * 4;
	const aligned = (bytesPerRow + 255) & ~255;
	if (aligned !== bytesPerRow) {
		const paddingT0 = performance.now();
		const padded = new Uint8Array(aligned * h);
		for (let row = 0; row < h; row++) {
			padded.set(
				pixels.subarray(row * bytesPerRow, (row + 1) * bytesPerRow),
				row * aligned,
			);
		}
		if (paddingTimingSink) paddingTimingSink((performance.now() - paddingT0) * 1000);
		device.queue.writeTexture(
			{ texture },
			padded,
			{ offset: 0, bytesPerRow: aligned, rowsPerImage: h },
			{ width: w, height: h },
		);
	} else {
		device.queue.writeTexture(
			{ texture },
			pixels,
			{ offset: 0, bytesPerRow, rowsPerImage: h },
			{ width: w, height: h },
		);
	}
}

/**
 * Capability self-test: renders a 4x4 clear into an offscreen texture and
 * reads it back. A broken (blocklisted) adapter accepts device creation but
 * executes nothing, yielding all zeros — in that case WebGPU must not be
 * trusted with the monitor, and the WebGL2 backend is used instead.
 * Never throws; the answer has its own timeout.
 */
export async function probeWebGPU(): Promise<boolean> {
	const gpu = (navigator as Navigator & { gpu?: GPU }).gpu;
	if (!gpu) return false;
	/** Resolves to null after `ms`; never rejects, so races stay clean. */
	const withTimeout = <T,>(promise: Promise<T>, ms: number): Promise<T | null> =>
		Promise.race([
			promise,
			new Promise<null>((resolve) => {
				setTimeout(() => resolve(null), ms);
			}),
		]);
	let device: GPUDevice | null = null;
	try {
		const adapter = await withTimeout(
			gpu.requestAdapter({ powerPreference: "high-performance" }),
			3000,
		);
		if (!adapter) return false;
		device = await withTimeout(adapter.requestDevice(), 3000);
		if (!device) return false;
		const tex = device.createTexture({
			size: { width: 4, height: 4 },
			format: "rgba8unorm",
			usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC,
		});
		const enc = device.createCommandEncoder();
		const pass = enc.beginRenderPass({
			colorAttachments: [{
				view: tex.createView(),
				loadOp: "clear",
				storeOp: "store",
				clearValue: { r: 1, g: 1, b: 1, a: 1 },
			}],
		});
		pass.end();
		const buf = device.createBuffer({
			size: 256,
			usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ,
		});
		enc.copyTextureToBuffer(
			{ texture: tex },
			{ buffer: buf, bytesPerRow: 256, rowsPerImage: 4 },
			{ width: 4, height: 4 },
		);
		device.queue.submit([enc.finish()]);
		await buf.mapAsync(GPUMapMode.READ);
		const v = new Uint8Array(buf.getMappedRange());
		const alive = v[0] !== 0 || v[1] !== 0 || v[2] !== 0;
		buf.unmap();
		tex.destroy();
		buf.destroy();
		return alive;
	} catch {
		return false;
	} finally {
		try {
			device?.destroy();
		} catch {
			/* best effort */
		}
	}
}

export async function createWebGPURenderer(
	canvas: HTMLCanvasElement,
	onDeviceLost?: (message: string) => void,
): Promise<BlitRenderer> {
	const gpu = (navigator as Navigator & { gpu?: GPU }).gpu;
	if (!gpu) throw new Error("navigator.gpu is missing");
	const adapter = await gpu.requestAdapter({ powerPreference: "high-performance" });
	if (!adapter) throw new Error("requestAdapter returned no adapter");
	const device = await adapter.requestDevice({
		requiredLimits: {
			maxTextureDimension2D: 16384,
			maxBufferSize: 1 << 30,
			maxStorageBufferBindingSize: 1 << 30,
		},
	});
	device.lost.then((info) => {
		onDeviceLost?.(info.message);
	});
	const context = canvas.getContext("webgpu") as GPUCanvasContext | null;
	if (!context) {
		device.destroy();
		throw new Error("canvas.getContext('webgpu') returned null");
	}
	const format = gpu.getPreferredCanvasFormat();

	const module = device.createShaderModule({ code: BLIT_WGSL });
	const pipelineLayout = device.createBindGroupLayout({
		entries: [
			{ binding: 0, visibility: GPUShaderStage.FRAGMENT, texture: {} },
			{ binding: 1, visibility: GPUShaderStage.FRAGMENT, sampler: { type: "filtering" } },
			{ binding: 2, visibility: GPUShaderStage.FRAGMENT, buffer: { type: "uniform" } },
		],
	});
	const pipeline = device.createRenderPipeline({
		layout: device.createPipelineLayout({ bindGroupLayouts: [pipelineLayout] }),
		vertex: { module, entryPoint: "vs_main" },
		fragment: { module, entryPoint: "fs_main", targets: [{ format }] },
		primitive: { topology: "triangle-list" },
	});
	const sampler = device.createSampler({
		magFilter: "linear",
		minFilter: "linear",
		addressModeU: "clamp-to-edge",
		addressModeV: "clamp-to-edge",
	});
	const uniformBuffer = device.createBuffer({
		size: 16,
		usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
	});

	let texture: GPUTexture | null = null;
	let textureView: GPUTextureView | null = null;

	const drawWith = (uv: Float32Array) => {
		if (!textureView) return;
		device.queue.writeBuffer(uniformBuffer, 0, uv.buffer as ArrayBuffer);
		const bindGroup = device.createBindGroup({
			layout: pipelineLayout,
			entries: [
				{ binding: 0, resource: textureView },
				{ binding: 1, resource: sampler },
				{ binding: 2, resource: { buffer: uniformBuffer } },
			],
		});
		const encoder = device.createCommandEncoder();
		const pass = encoder.beginRenderPass({
			colorAttachments: [{
				view: context.getCurrentTexture().createView(),
				loadOp: "clear",
				storeOp: "store",
				clearValue: { r: 0, g: 0, b: 0, a: 1 },
			}],
		});
		pass.setPipeline(pipeline);
		pass.setBindGroup(0, bindGroup);
		pass.draw(3);
		pass.end();
		device.queue.submit([encoder.finish()]);
	};

	return {
		kind: "webgpu",
		resize() {
			const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
			const w = Math.max(1, Math.floor(canvas.clientWidth * dpr));
			const h = Math.max(1, Math.floor(canvas.clientHeight * dpr));
			if (canvas.width !== w || canvas.height !== h) {
				canvas.width = w;
				canvas.height = h;
				context.configure({ device, format, alphaMode: "opaque" });
			}
		},
		upload(w, h, pixels, uv) {
			if (!texture || texture.width !== w || texture.height !== h) {
				texture?.destroy();
				texture = device.createTexture({
					size: { width: w, height: h },
					format: "rgba8unorm",
					usage:
						GPUTextureUsage.TEXTURE_BINDING |
						GPUTextureUsage.COPY_DST |
						GPUTextureUsage.RENDER_ATTACHMENT,
				});
				textureView = texture.createView();
			}
			uploadPadded(device, texture, w, h, pixels);
			drawWith(uv);
		},
		redraw(uv) {
			drawWith(uv);
		},
		destroy() {
			texture?.destroy();
			texture = null;
			textureView = null;
			device.destroy();
		},
	};
}

/* ------------------------------------------------------------------ */
/* WebGL2 (ANGLE)                                                      */
/* ------------------------------------------------------------------ */

const VS_GLSL = `#version 300 es
out vec2 uv;
void main() {
  vec2 pos[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
  vec2 p = pos[gl_VertexID];
  uv = vec2((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
  gl_Position = vec4(p, 0.0, 1.0);
}
`;

const FS_GLSL = `#version 300 es
precision mediump float;
in vec2 uv;
uniform sampler2D t_frame;
uniform vec4 uniforms; // uv_scale.xy, uv_offset.xy
out vec4 fragColor;
void main() {
  vec2 media_uv = (uv - uniforms.zw) / uniforms.xy;
  if (media_uv.x < 0.0 || media_uv.x > 1.0 || media_uv.y < 0.0 || media_uv.y > 1.0) {
    fragColor = vec4(0.0, 0.0, 0.0, 1.0);
    return;
  }
  fragColor = texture(t_frame, media_uv);
}
`;

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
	const shader = gl.createShader(type);
	if (!shader) throw new Error("createShader returned null");
	gl.shaderSource(shader, src);
	gl.compileShader(shader);
	if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
		const log = gl.getShaderInfoLog(shader) ?? "unknown shader error";
		gl.deleteShader(shader);
		throw new Error(log);
	}
	return shader;
}

/**
 * WebGL2 backend — the same blit, expressed in ESSL 3.00 and fed by the
 * same bytes. No row-alignment padding required (`UNPACK_ALIGNMENT = 1`),
 * so frames of any width upload directly.
 */
export function createWebGL2Renderer(
	canvas: HTMLCanvasElement,
	onContextLost?: (message: string) => void,
): BlitRenderer {
	const gl = canvas.getContext("webgl2", {
		alpha: false,
		antialias: false,
		depth: false,
		stencil: false,
		powerPreference: "high-performance",
		preserveDrawingBuffer: false,
	});
	if (!gl) throw new Error("canvas.getContext('webgl2') returned null");

	const onLost = (event: Event) => {
		event.preventDefault();
		onContextLost?.("WebGL2 context lost");
	};
	canvas.addEventListener("webglcontextlost", onLost);

	const vs = compileShader(gl, gl.VERTEX_SHADER, VS_GLSL);
	const fs = compileShader(gl, gl.FRAGMENT_SHADER, FS_GLSL);
	const program = gl.createProgram();
	if (!program) throw new Error("createProgram returned null");
	gl.attachShader(program, vs);
	gl.attachShader(program, fs);
	gl.linkProgram(program);
	if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
		throw new Error(gl.getProgramInfoLog(program) ?? "program link failed");
	}
	gl.deleteShader(vs);
	gl.deleteShader(fs);
	gl.useProgram(program);
	const uvLoc = gl.getUniformLocation(program, "uniforms");
	if (!uvLoc) throw new Error("uniforms uniform not found");

	gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
	const texture = gl.createTexture();
	if (!texture) throw new Error("createTexture returned null");
	gl.bindTexture(gl.TEXTURE_2D, texture);
	gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
	gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
	gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
	gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

	let texWidth = 0;
	let texHeight = 0;

	const draw = (uv: Float32Array) => {
		gl.viewport(0, 0, canvas.width, canvas.height);
		gl.clearColor(0, 0, 0, 1);
		gl.clear(gl.COLOR_BUFFER_BIT);
		if (texWidth === 0) return; // no frame uploaded yet
		gl.bindTexture(gl.TEXTURE_2D, texture);
		gl.uniform4fv(uvLoc, uv);
		gl.drawArrays(gl.TRIANGLES, 0, 3);
	};

	return {
		kind: "webgl2",
		resize() {
			const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
			const w = Math.max(1, Math.floor(canvas.clientWidth * dpr));
			const h = Math.max(1, Math.floor(canvas.clientHeight * dpr));
			if (canvas.width !== w || canvas.height !== h) {
				canvas.width = w;
				canvas.height = h;
			}
		},
		upload(w, h, pixels, uv) {
			gl.bindTexture(gl.TEXTURE_2D, texture);
			if (texWidth !== w || texHeight !== h) {
				gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
				texWidth = w;
				texHeight = h;
			} else {
				gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
			}
			draw(uv);
		},
		redraw(uv) {
			draw(uv);
		},
		destroy() {
			canvas.removeEventListener("webglcontextlost", onLost);
			gl.deleteTexture(texture);
			gl.deleteProgram(program);
			const lose = gl.getExtension("WEBGL_lose_context");
			lose?.loseContext();
			texWidth = 0;
			texHeight = 0;
		},
	};
}
