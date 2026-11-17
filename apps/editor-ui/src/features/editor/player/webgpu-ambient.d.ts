/**
 * Ambient minimal WebGPU declarations used by webgpu-preview-canvas.tsx.
 *
 * The project deliberately does not depend on `@webgpu/types` (the web
 * editor must keep its frozen dependency graph; I.6). Only the handful of
 * interfaces this module touches are declared. If the canvas is ever
 * upstreamed into a shared package, adopt `@webgpu/types` instead.
 */

declare global {
	interface GPUDeviceLostInfo {
		message: string;
	}

	interface GPURequestAdapterOptions {
		powerPreference?: "low-power" | "high-performance";
	}

	interface GPUAdapter {
		requestDevice(descriptor?: GPUDeviceDescriptor): Promise<GPUDevice>;
	}

	interface GPUDeviceDescriptor {
		requiredLimits?: Record<string, number>;
		label?: string;
	}

	interface GPUTextureUsageFlags {}
	interface GPUBufferUsageFlags {}

	interface GPUDevice {
		lost: Promise<GPUDeviceLostInfo>;
		features: Set<string>;
		limits: Record<string, number>;
		queue: GPUQueue;
		createShaderModule(descriptor: { code: string }): GPUShaderModule;
		createBindGroupLayout(descriptor: GPUBindGroupLayoutDescriptor): GPUBindGroupLayout;
		createPipelineLayout(descriptor: GPUPipelineLayoutDescriptor): GPUPipelineLayout;
		createRenderPipeline(descriptor: GPURenderPipelineDescriptor): GPURenderPipeline;
		createSampler(descriptor?: GPUSamplerDescriptor): GPUSampler;
		createBuffer(descriptor: GPUBufferDescriptor): GPUBuffer;
		createTexture(descriptor: GPUTextureDescriptor): GPUTexture;
		createBindGroup(descriptor: GPUBindGroupDescriptor): GPUBindGroup;
		createCommandEncoder(): GPUCommandEncoder;
		destroy(): void;
	}

	interface GPUQueue {
		writeBuffer(buffer: GPUBuffer, offset: number, data: ArrayBuffer | ArrayBufferView): void;
		writeTexture(
			destination: GPUImageCopyTexture,
			data: ArrayBuffer | ArrayBufferView,
			dataLayout: GPUImageDataLayout,
			size: GPUExtent3D,
		): void;
		submit(commandBuffers: GPUCommandBuffer[]): void;
	}

	interface GPUShaderModule {}

	interface GPUBindGroupLayout {}
	interface GPUPipelineLayout {}
	interface GPURenderPipeline {
		label?: string;
	}

	interface GPUPipelineLayoutDescriptor {
		bindGroupLayouts: GPUBindGroupLayout[];
		label?: string;
	}

	interface GPUBindGroupLayoutEntry {
		binding: number;
		visibility: number;
		texture?: GPUTextureBindingLayout;
		sampler?: GPUSamplerBindingLayout;
		buffer?: GPUBufferBindingLayout;
	}

	interface GPUTextureBindingLayout {}
	interface GPUSamplerBindingLayout {
		type?: "filtering" | "non-filtering" | "comparison";
	}
	interface GPUBufferBindingLayout {
		type?: "uniform" | "storage" | "read-only-storage";
		hasDynamicOffset?: boolean;
		minBindingSize?: number;
	}

	interface GPUBindGroupLayoutDescriptor {
		entries: GPUBindGroupLayoutEntry[];
		label?: string;
	}

	interface GPURenderPipelineDescriptor {
		layout?: GPUPipelineLayout;
		vertex: {
			module: GPUShaderModule;
			entryPoint: string;
			buffers?: GPUVertexBufferLayout[];
		};
		fragment: {
			module: GPUShaderModule;
			entryPoint: string;
			targets: GPUColorTargetState[];
		};
		primitive?: GPUPrimitiveState;
	}

	interface GPUVertexBufferLayout {}
	interface GPUColorTargetState {
		format: GPUTextureFormat;
		blend?: GPUBlendState;
		writeMask?: number;
	}

	interface GPUBlendState {}
	interface GPUPrimitiveState {
		topology?: "triangle-list" | "triangle-strip" | "line-list" | "line-strip" | "point-list";
	}

	interface GPUSampler {}
	interface GPUSamplerDescriptor {
		magFilter?: GPUFilterMode;
		minFilter?: GPUFilterMode;
		addressModeU?: GPUAddressMode;
		addressModeV?: GPUAddressMode;
		addressModeW?: GPUAddressMode;
		maxAnisotropy?: number;
	}

	type GPUFilterMode = "nearest" | "linear";
	type GPUAddressMode = "clamp-to-edge" | "repeat" | "mirror-repeat";

	interface GPUBuffer {
		destroy(): void;
		size: number;
	}

	interface GPUBufferDescriptor {
		size: number;
		usage: number;
		label?: string;
	}

	interface GPUTexture {
		width: number;
		height: number;
		createView(descriptor?: GPUTextureViewDescriptor): GPUTextureView;
		destroy(): void;
	}

	interface GPUTextureDescriptor {
		size: GPUExtent3D;
		format: GPUTextureFormat;
		usage: number;
		label?: string;
	}

	interface GPUExtent3D {
		width: number;
		height?: number;
		depthOrArrayLayers?: number;
	}

	interface GPUTextureView {}
	interface GPUTextureViewDescriptor {}

	interface GPUImageCopyTexture {
		texture: GPUTexture;
		mipLevel?: number;
		origin?: GPUOrigin3D;
		aspect?: "all" | "stencil-only" | "depth-only";
	}

	interface GPUOrigin3D {
		x?: number;
		y?: number;
		z?: number;
	}

	interface GPUImageDataLayout {
		offset?: number;
		bytesPerRow?: number;
		rowsPerImage?: number;
	}

	interface GPUBindGroupDescriptor {
		layout: GPUBindGroupLayout;
		entries: GPUBindGroupEntry[];
		label?: string;
	}

	interface GPUBindGroupEntry {
		binding: number;
		resource: GPUBufferBinding | GPUSampler | GPUTextureView;
	}

	interface GPUBufferBinding {
		buffer: GPUBuffer;
		offset?: number;
		size?: number;
	}

	interface GPUBindGroup {}

	interface GPUCommandBuffer {}
	interface GPUCommandEncoder {
		beginRenderPass(descriptor: GPURenderPassDescriptor): GPURenderPassEncoder;
		copyTextureToBuffer(
			source: GPUImageCopyTexture,
			destination: GPUImageCopyBuffer,
			size: GPUExtent3D,
		): void;
		finish(): GPUCommandBuffer;
	}

	interface GPUImageCopyBuffer {
		buffer: GPUBuffer;
		offset?: number;
		bytesPerRow?: number;
		rowsPerImage?: number;
	}

	interface GPUBuffer {
		destroy(): void;
		size: number;
		mapAsync(mode: number, offset?: number, size?: number): Promise<undefined>;
		getMappedRange(offset?: number, size?: number): ArrayBuffer;
		unmap(): void;
	}

	const GPUMapMode: {
		READ: number;
		WRITE: number;
	};

	interface GPURenderPassEncoder {
		setPipeline(pipeline: GPURenderPipeline): void;
		setBindGroup(index: number, bindGroup: GPUBindGroup): void;
		draw(vertexCount: number, instanceCount?: number, firstVertex?: number, firstInstance?: number): void;
		end(): void;
	}

	interface GPURenderPassDescriptor {
		colorAttachments: GPURenderPassColorAttachment[];
		label?: string;
	}

	interface GPURenderPassColorAttachment {
		view: GPUTextureView;
		loadOp: "clear" | "load";
		storeOp: "store" | "discard";
		clearValue?: GPUColor;
	}

	interface GPUColor {
		r: number;
		g: number;
		b: number;
		a: number;
	}

	interface GPUCanvasContext {
		configure(configuration: GPUCanvasConfiguration): void;
		getCurrentTexture(): GPUTexture;
		unconfigure(): void;
	}

	interface GPUCanvasConfiguration {
		device: GPUDevice;
		format: GPUTextureFormat;
		alphaMode?: "opaque" | "premultiplied";
	}

	interface GPU {
		requestAdapter(options?: GPURequestAdapterOptions): Promise<GPUAdapter | null>;
		getPreferredCanvasFormat(): GPUTextureFormat;
	}

	interface Navigator {
		readonly gpu?: GPU;
	}

	const GPUBufferUsage: {
		VERTEX: number;
		INDEX: number;
		UNIFORM: number;
		STORAGE: number;
		INDIRECT: number;
		QUERY_RESOLVE: number;
		COPY_SRC: number;
		COPY_DST: number;
		MAP_READ: number;
		MAP_WRITE: number;
	};

	const GPUTextureUsage: {
		COPY_SRC: number;
		COPY_DST: number;
		TEXTURE_BINDING: number;
		STORAGE_BINDING: number;
		RENDER_ATTACHMENT: number;
	};

	const GPUShaderStage: {
		VERTEX: number;
		FRAGMENT: number;
		COMPUTE: number;
	};

	type GPUTextureFormat = string;
}

export {};
