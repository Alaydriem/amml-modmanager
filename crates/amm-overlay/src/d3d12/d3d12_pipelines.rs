use std::ffi::c_void;
use std::mem::ManuallyDrop;

use amm_abi::types::{AmmSamplerKind, AmmVertex};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::{
    D3D_ROOT_SIGNATURE_VERSION_1_0, D3D12_BLEND_INV_DEST_ALPHA, D3D12_BLEND_INV_SRC_ALPHA, D3D12_BLEND_ONE,
    D3D12_BLEND_OP_ADD, D3D12_COLOR_WRITE_ENABLE_ALL, D3D12_COMPARISON_FUNC_ALWAYS, D3D12_CULL_MODE_NONE,
    D3D12_DEPTH_STENCIL_DESC, D3D12_DEPTH_WRITE_MASK_ZERO, D3D12_DESCRIPTOR_HEAP_DESC,
    D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, D3D12_DESCRIPTOR_RANGE,
    D3D12_DESCRIPTOR_RANGE_TYPE, D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER, D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
    D3D12_FILL_MODE_SOLID, D3D12_FILTER, D3D12_FILTER_MIN_MAG_MIP_LINEAR, D3D12_FILTER_MIN_MAG_MIP_POINT,
    D3D12_FLOAT32_MAX, D3D12_GPU_DESCRIPTOR_HANDLE, D3D12_GRAPHICS_PIPELINE_STATE_DESC,
    D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, D3D12_INPUT_ELEMENT_DESC, D3D12_INPUT_LAYOUT_DESC, D3D12_LOGIC_OP_NOOP,
    D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE, D3D12_RASTERIZER_DESC, D3D12_RENDER_TARGET_BLEND_DESC,
    D3D12_ROOT_CONSTANTS, D3D12_ROOT_DESCRIPTOR_TABLE, D3D12_ROOT_PARAMETER, D3D12_ROOT_PARAMETER_0,
    D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, D3D12_ROOT_SIGNATURE_DESC,
    D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT, D3D12_SAMPLER_DESC, D3D12_SHADER_BYTECODE,
    D3D12_SHADER_VISIBILITY_PIXEL, D3D12_SHADER_VISIBILITY_VERTEX, D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
    D3D12SerializeRootSignature, ID3D12DescriptorHeap, ID3D12Device, ID3D12PipelineState, ID3D12RootSignature,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R32G32_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::core::{Interface, PCSTR, s};

use crate::layer_renderer::LayerRenderer;
use crate::overlay_error::OverlayError;

/// The root signature, the pipeline of each pixel shader and the two samplers that draw the layers on a target of one
/// format. Shaders, vertex layout, blend, raster and sampler states equal those of `LayerRenderer`.
///
/// A draw sets the root signature, a pipeline, both descriptor heaps (the textures' and `sampler_heap`), the root
/// constants `CONSTANTS` (the target width and height, then two zeros) and the tables `TEXTURE` and `SAMPLER`.
pub struct D3d12Pipelines {
    root: ID3D12RootSignature,
    // by the shader number of a draw command
    states: Vec<ID3D12PipelineState>,
    // linear then point
    samplers: ID3D12DescriptorHeap,
    sampler_step: u32,
    format: u32,
}

impl D3d12Pipelines {
    pub const CONSTANTS: u32 = 0;
    pub const TEXTURE: u32 = 1;
    pub const SAMPLER: u32 = 2;

    /// The pipelines for targets of `format`, made on the calling thread.
    pub fn new(device: &ID3D12Device, format: u32) -> Result<Self, OverlayError> {
        let root = Self::root(device)?;
        let states = LayerRenderer::PIXEL_CODE
            .iter()
            .map(|code| Self::pipeline(device, &root, code, format))
            .collect::<Result<Vec<_>, _>>()?;
        let heap = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER,
            NumDescriptors: 2,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        // SAFETY: the description lives for the call
        let samplers: ID3D12DescriptorHeap = unsafe { device.CreateDescriptorHeap(&heap) }
            .map_err(|source| OverlayError::Create { object: "sampler heap", source })?;
        // SAFETY: a plain query of the device
        let sampler_step = unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER) };
        for (index, filter) in [D3D12_FILTER_MIN_MAG_MIP_LINEAR, D3D12_FILTER_MIN_MAG_MIP_POINT].into_iter().enumerate()
        {
            // SAFETY: the heap holds two samplers, and the description lives for the call
            unsafe {
                let mut at = samplers.GetCPUDescriptorHandleForHeapStart();
                at.ptr += index * sampler_step as usize;
                device.CreateSampler(&Self::sampler_desc(filter), at);
            }
        }
        Ok(Self { root, states, samplers, sampler_step, format })
    }

    /// The `DXGI_FORMAT` of the targets these pipelines draw on.
    pub fn format(&self) -> u32 {
        self.format
    }

    pub fn root_signature(&self) -> &ID3D12RootSignature {
        &self.root
    }

    /// The pipeline of the pixel shader a draw command names, or `None` for an unknown one.
    pub fn state(&self, shader: u8) -> Option<&ID3D12PipelineState> {
        self.states.get(usize::from(shader))
    }

    pub fn sampler_heap(&self) -> &ID3D12DescriptorHeap {
        &self.samplers
    }

    /// The descriptor of the sampler a draw command names, or `None` for an unknown one.
    pub fn sampler(&self, kind: u8) -> Option<D3D12_GPU_DESCRIPTOR_HANDLE> {
        let index = match kind {
            k if k == AmmSamplerKind::Linear as u8 => 0,
            k if k == AmmSamplerKind::Nearest as u8 => 1,
            _ => return None,
        };
        // SAFETY: the heap is live and shader visible
        let start = unsafe { self.samplers.GetGPUDescriptorHandleForHeapStart() };
        Some(D3D12_GPU_DESCRIPTOR_HANDLE { ptr: start.ptr + index * u64::from(self.sampler_step) })
    }

    fn sampler_desc(filter: D3D12_FILTER) -> D3D12_SAMPLER_DESC {
        D3D12_SAMPLER_DESC {
            Filter: filter,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
            MaxLOD: D3D12_FLOAT32_MAX,
            ..Default::default()
        }
    }

    // one table of one descriptor at register 0, seen by the pixel shader
    fn table(range: &D3D12_DESCRIPTOR_RANGE) -> D3D12_ROOT_PARAMETER {
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: range },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        }
    }

    fn range(kind: D3D12_DESCRIPTOR_RANGE_TYPE) -> D3D12_DESCRIPTOR_RANGE {
        D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: 0,
        }
    }

    fn root(device: &ID3D12Device) -> Result<ID3D12RootSignature, OverlayError> {
        let textures = Self::range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV);
        let samplers = Self::range(D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER);
        // in the order of CONSTANTS, TEXTURE and SAMPLER
        let parameters = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 4 },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_VERTEX,
            },
            Self::table(&textures),
            Self::table(&samplers),
        ];
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: parameters.len() as u32,
            pParameters: parameters.as_ptr(),
            NumStaticSamplers: 0,
            pStaticSamplers: std::ptr::null(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
        };
        let mut blob: Option<ID3DBlob> = None;
        // SAFETY: the description and what it points to live for the call
        let result = unsafe { D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1_0, &mut blob, None) };
        let blob = OverlayError::created("root signature blob", result, blob)?;
        // SAFETY: the blob owns its bytes for as long as it lives, and it outlives the call
        unsafe {
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            device.CreateRootSignature(0, bytes)
        }
        .map_err(|source| OverlayError::Create { object: "root signature", source })
    }

    fn element(name: PCSTR, format: DXGI_FORMAT, offset: usize) -> D3D12_INPUT_ELEMENT_DESC {
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: name,
            SemanticIndex: 0,
            Format: format,
            InputSlot: 0,
            AlignedByteOffset: offset as u32,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        }
    }

    fn code(bytes: &[u8]) -> D3D12_SHADER_BYTECODE {
        D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast::<c_void>(), BytecodeLength: bytes.len() }
    }

    fn pipeline(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        pixel_code: &[u8],
        format: u32,
    ) -> Result<ID3D12PipelineState, OverlayError> {
        let elements = [
            Self::element(s!("POSITION"), DXGI_FORMAT_R32G32_FLOAT, std::mem::offset_of!(AmmVertex, pos)),
            Self::element(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, std::mem::offset_of!(AmmVertex, uv)),
            Self::element(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, std::mem::offset_of!(AmmVertex, color)),
        ];
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            // SAFETY: the value is never dropped, so it releases no reference, and `root` outlives the call
            pRootSignature: ManuallyDrop::new(Some(unsafe { ID3D12RootSignature::from_raw(root.as_raw()) })),
            VS: Self::code(LayerRenderer::VERTEX_CODE),
            PS: Self::code(pixel_code),
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                DepthEnable: false.into(),
                DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ZERO,
                DepthFunc: D3D12_COMPARISON_FUNC_ALWAYS,
                StencilEnable: false.into(),
                ..Default::default()
            },
            InputLayout: D3D12_INPUT_LAYOUT_DESC {
                pInputElementDescs: elements.as_ptr(),
                NumElements: elements.len() as u32,
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        desc.RTVFormats[0] = DXGI_FORMAT(format as i32);
        desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            LogicOpEnable: false.into(),
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_INV_DEST_ALPHA,
            DestBlendAlpha: D3D12_BLEND_ONE,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        // SAFETY: the description and everything it points to live for the call
        unsafe { device.CreateGraphicsPipelineState(&desc) }
            .map_err(|source| OverlayError::Create { object: "pipeline state", source })
    }
}
