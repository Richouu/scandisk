//! Dessine une image d'egui avec DirectX 11, sur le rendu logiciel de Windows (WARP).
//! Cette partie encapsule tout l'`unsafe` de l'affichage de secours.
#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;

use eframe::egui::epaint::{ClippedPrimitive, ImageData, ImageDelta, Primitive, Vertex};
use eframe::egui::{
    Rect, TextureFilter, TextureId, TextureOptions, TextureWrapMode, TexturesDelta,
};
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_WARP, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_FLAG, D3D11_BIND_INDEX_BUFFER,
    D3D11_BIND_SHADER_RESOURCE, D3D11_BIND_VERTEX_BUFFER, D3D11_BLEND_DESC,
    D3D11_BLEND_INV_DEST_ALPHA, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD,
    D3D11_BOX, D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMPARISON_NEVER,
    D3D11_CREATE_DEVICE_FLAG, D3D11_CULL_NONE, D3D11_FILL_SOLID, D3D11_FILTER,
    D3D11_FILTER_MIN_LINEAR_MAG_MIP_POINT, D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
    D3D11_FILTER_MIN_MAG_MIP_POINT, D3D11_FILTER_MIN_POINT_MAG_LINEAR_MIP_POINT, D3D11_FLOAT32_MAX,
    D3D11_INPUT_ELEMENT_DESC, D3D11_INPUT_PER_VERTEX_DATA, D3D11_RASTERIZER_DESC,
    D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE_ADDRESS_MIRROR, D3D11_TEXTURE_ADDRESS_WRAP,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_IMMUTABLE, D3D11_VIEWPORT,
    D3D11CreateDevice, ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11InputLayout, ID3D11PixelShader, ID3D11RasterizerState, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R32_UINT,
    DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISwapChain1,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{Error, HRESULT, Interface, PCSTR, Result, s, w};

/// Plus grande texture demandée à egui : tout appareil DirectX 11 en accepte de 16384.
pub const MAX_TEXTURE_SIDE: usize = 8192;

/// Positions en points, couleurs prémultipliées en gamma, comme egui les donne.
const SHADERS: &str = "
cbuffer Screen : register(b0) { float2 size; float2 unused; };
Texture2D image : register(t0);
SamplerState filtering : register(s0);
struct Corner { float4 position : SV_POSITION; float2 uv : TEXCOORD; float4 color : COLOR; };
Corner vs_main(float2 position : POSITION, float2 uv : TEXCOORD, float4 color : COLOR) {
    Corner corner;
    corner.position = float4(2.0 * position.x / size.x - 1.0, 1.0 - 2.0 * position.y / size.y, 0.0, 1.0);
    corner.uv = uv;
    corner.color = color;
    return corner;
}
float4 ps_main(Corner corner) : SV_TARGET { return corner.color * image.Sample(filtering, corner.uv); }
";

/// `D3DCompile`, avec des pointeurs nus pour les interfaces.
type Compile = unsafe extern "system" fn(
    *const c_void,
    usize,
    PCSTR,
    *const c_void,
    *mut c_void,
    PCSTR,
    PCSTR,
    u32,
    u32,
    *mut Option<ID3DBlob>,
    *mut Option<ID3DBlob>,
) -> HRESULT;

struct Texture {
    image: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    sampler: ID3D11SamplerState,
}

/// Appareil DirectX 11 et ce qu'il faut pour dessiner les triangles d'egui.
pub struct Painter {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vertex_shader: ID3D11VertexShader,
    pixel_shader: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    textures: HashMap<TextureId, Texture>,
}

impl Painter {
    pub fn new() -> Result<Painter> {
        let mut device = None;
        let mut context = None;
        // SAFETY: sorties locales, pas d'adaptateur ni de module (WARP n'en veut pas).
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device: ID3D11Device = made(device)?;
        let context = made(context)?;
        let vertex_code = compile(s!("vs_main"), s!("vs_4_0"))?;
        let pixel_code = compile(s!("ps_main"), s!("ps_4_0"))?;
        let element = |name, format, offset| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: name,
            SemanticIndex: 0,
            Format: format,
            InputSlot: 0,
            AlignedByteOffset: offset,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        };
        // Disposition de `epaint::Vertex` : position, coordonnées de texture, couleur.
        let elements = [
            element(s!("POSITION"), DXGI_FORMAT_R32G32_FLOAT, 0),
            element(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, 8),
            element(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, 16),
        ];
        let mut blending = D3D11_BLEND_DESC::default();
        blending.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_INV_DEST_ALPHA,
            DestBlendAlpha: D3D11_BLEND_ONE,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let rasterizing = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            DepthClipEnable: true.into(),
            ScissorEnable: true.into(),
            ..Default::default()
        };
        let (mut vertex_shader, mut pixel_shader, mut layout) = (None, None, None);
        let (mut blend, mut raster) = (None, None);
        // SAFETY: descriptions et code compilé locaux, vivants pendant les appels ; sorties
        // locales.
        unsafe {
            device.CreateVertexShader(&vertex_code, None, Some(&mut vertex_shader))?;
            device.CreatePixelShader(&pixel_code, None, Some(&mut pixel_shader))?;
            device.CreateInputLayout(&elements, &vertex_code, Some(&mut layout))?;
            device.CreateBlendState(&blending, Some(&mut blend))?;
            device.CreateRasterizerState(&rasterizing, Some(&mut raster))?;
        }
        Ok(Painter {
            vertex_shader: made(vertex_shader)?,
            pixel_shader: made(pixel_shader)?,
            layout: made(layout)?,
            blend: made(blend)?,
            raster: made(raster)?,
            textures: HashMap::new(),
            device,
            context,
        })
    }

    /// Dessine une image sur `target`, de `size` pixels : textures nouvelles ou modifiées,
    /// fond, triangles, puis textures abandonnées.
    pub fn draw(
        &mut self,
        target: &ID3D11RenderTargetView,
        size: [u32; 2],
        pixels_per_point: f32,
        background: [f32; 4],
        primitives: &[ClippedPrimitive],
        mut textures: TexturesDelta,
    ) -> Result<()> {
        for (id, deltas) in textures.set.drain() {
            for delta in &deltas {
                self.set_texture(id, delta)?;
            }
        }
        // SAFETY: `target` vient du même appareil.
        unsafe { self.context.ClearRenderTargetView(target, &background) };
        self.draw_primitives(target, size, pixels_per_point, primitives)?;
        for id in textures.free.drain() {
            self.textures.remove(&id);
        }
        Ok(())
    }

    fn draw_primitives(
        &self,
        target: &ID3D11RenderTargetView,
        size: [u32; 2],
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
    ) -> Result<()> {
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut draws = Vec::new();
        for ClippedPrimitive {
            clip_rect,
            primitive,
        } in primitives
        {
            // ScanDisk ne dessine jamais lui-même avec la carte graphique (`PaintCallback`).
            let Primitive::Mesh(mesh) = primitive else {
                continue;
            };
            let scissor = scissor(*clip_rect, pixels_per_point, size);
            let texture = self.textures.get(&mesh.texture_id);
            let (Some(scissor), Some(texture), false) = (scissor, texture, mesh.indices.is_empty())
            else {
                continue;
            };
            draws.push((
                scissor,
                texture,
                count(mesh.indices.len())?,
                count(indices.len())?,
                i32::try_from(vertices.len()).map_err(|_| Error::from(E_FAIL))?,
            ));
            vertices.extend_from_slice(&mesh.vertices);
            indices.extend_from_slice(&mesh.indices);
        }
        if draws.is_empty() {
            return Ok(());
        }
        let width = size[0] as f32;
        let height = size[1] as f32;
        let screen = [
            width / pixels_per_point,
            height / pixels_per_point,
            0.0,
            0.0,
        ];
        let screen = self.buffer(&screen, D3D11_BIND_CONSTANT_BUFFER)?;
        let vertices = Some(self.buffer(&vertices, D3D11_BIND_VERTEX_BUFFER)?);
        let indices = self.buffer(&indices, D3D11_BIND_INDEX_BUFFER)?;
        let stride = count(size_of::<Vertex>())?;
        let offset = 0;
        let viewport = D3D11_VIEWPORT {
            Width: width,
            Height: height,
            MaxDepth: 1.0,
            ..Default::default()
        };
        let context = &self.context;
        // SAFETY: toutes les ressources viennent du même appareil et vivent pendant les appels ;
        // les indices de chaque dessin restent dans les tampons créés ci-dessus.
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            context.OMSetBlendState(&self.blend, None, u32::MAX);
            context.RSSetState(&self.raster);
            context.RSSetViewports(Some(&[viewport]));
            context.IASetInputLayout(&self.layout);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.IASetVertexBuffers(0, 1, Some(&vertices), Some(&stride), Some(&offset));
            context.IASetIndexBuffer(&indices, DXGI_FORMAT_R32_UINT, 0);
            context.VSSetShader(&self.vertex_shader, None);
            context.VSSetConstantBuffers(0, Some(&[Some(screen)]));
            context.PSSetShader(&self.pixel_shader, None);
            for (scissor, texture, length, start, base) in draws {
                context.RSSetScissorRects(Some(&[scissor]));
                context.PSSetShaderResources(0, Some(&[Some(texture.view.clone())]));
                context.PSSetSamplers(0, Some(&[Some(texture.sampler.clone())]));
                context.DrawIndexed(length, start, base);
            }
        }
        Ok(())
    }

    fn buffer<T: Copy>(&self, content: &[T], usage: D3D11_BIND_FLAG) -> Result<ID3D11Buffer> {
        let description = D3D11_BUFFER_DESC {
            ByteWidth: count(size_of_val(content))?,
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: usage.0 as u32,
            ..Default::default()
        };
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: content.as_ptr().cast(),
            ..Default::default()
        };
        let mut buffer = None;
        // SAFETY: `content` fait la taille annoncée et est copié pendant l'appel.
        unsafe {
            self.device
                .CreateBuffer(&description, Some(&data), Some(&mut buffer))?;
        }
        made(buffer)
    }

    /// Crée une texture, ou en remplace une partie.
    fn set_texture(&mut self, id: TextureId, delta: &ImageDelta) -> Result<()> {
        let ImageData::Color(image) = &delta.image;
        let (width, height) = (count(image.size[0])?, count(image.size[1])?);
        let pitch = count(image.size[0] * 4)?;
        if width == 0 || height == 0 || image.pixels.len() != image.size[0] * image.size[1] {
            return Ok(());
        }
        if let Some([left, top]) = delta.pos {
            let Some(texture) = self.textures.get(&id) else {
                return Ok(());
            };
            let (left, top) = (count(left)?, count(top)?);
            let (Some(right), Some(bottom)) = (left.checked_add(width), top.checked_add(height))
            else {
                return Err(E_FAIL.into());
            };
            let area = D3D11_BOX {
                left,
                top,
                front: 0,
                right,
                bottom,
                back: 1,
            };
            let mut size = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: la zone est vérifiée contre la taille de la texture, et l'image fait
            // `height` lignes de `pitch` octets.
            unsafe {
                texture.image.GetDesc(&mut size);
                if area.right > size.Width || area.bottom > size.Height {
                    return Err(E_FAIL.into());
                }
                self.context.UpdateSubresource(
                    &texture.image,
                    0,
                    Some(&area),
                    image.pixels.as_ptr().cast(),
                    pitch,
                    0,
                );
            }
            return Ok(());
        }
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: image.pixels.as_ptr().cast(),
            SysMemPitch: pitch,
            SysMemSlicePitch: 0,
        };
        let (mut texture, mut view, mut sampler) = (None, None, None);
        // SAFETY: l'image fait `height` lignes de `pitch` octets, copiées pendant l'appel ;
        // sorties locales.
        unsafe {
            self.device
                .CreateTexture2D(&description, Some(&data), Some(&mut texture))?;
        }
        let texture: ID3D11Texture2D = made(texture)?;
        // SAFETY: texture du même appareil, sorties locales.
        unsafe {
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))?;
            self.device
                .CreateSamplerState(&sampling(delta.options), Some(&mut sampler))?;
        }
        let texture = Texture {
            image: texture,
            view: made(view)?,
            sampler: made(sampler)?,
        };
        self.textures.insert(id, texture);
        Ok(())
    }
}

/// Surface de la fenêtre.
pub struct Surface {
    chain: IDXGISwapChain1,
    size: [u32; 2],
}

impl Surface {
    /// `window` doit rester ouverte plus longtemps que la surface.
    pub fn new(painter: &Painter, window: HWND, size: [u32; 2]) -> Result<Surface> {
        let size = size.map(|side| side.max(1));
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Width: size[0],
            Height: size[1],
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 1,
            SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
            ..Default::default()
        };
        // SAFETY: fenêtre valide de ce processus, description locale.
        let chain = unsafe {
            let factory: IDXGIFactory2 = painter
                .device
                .cast::<IDXGIDevice>()?
                .GetAdapter()?
                .GetParent()?;
            factory.CreateSwapChainForHwnd(&painter.device, window, &description, None, None)?
        };
        Ok(Surface { chain, size })
    }

    /// Suit la taille de la fenêtre, dessine et affiche.
    pub fn show(
        &mut self,
        painter: &mut Painter,
        size: [u32; 2],
        pixels_per_point: f32,
        background: [f32; 4],
        primitives: &[ClippedPrimitive],
        textures: TexturesDelta,
    ) -> Result<()> {
        let size = size.map(|side| side.max(1));
        if size != self.size {
            // SAFETY: plus aucune vue de l'ancienne image : celle de `show` est rendue à la fin
            // de chaque appel, et le contexte est détaché ici.
            unsafe {
                painter.context.ClearState();
                self.chain.ResizeBuffers(
                    0,
                    size[0],
                    size[1],
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
            }
            self.size = size;
        }
        let mut target = None;
        // SAFETY: image de la surface, du même appareil ; sortie locale.
        unsafe {
            let image: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            painter
                .device
                .CreateRenderTargetView(&image, None, Some(&mut target))?;
        }
        let target = made(target)?;
        painter.draw(
            &target,
            size,
            pixels_per_point,
            background,
            primitives,
            textures,
        )?;
        // SAFETY: surface valide.
        unsafe { self.chain.Present(1, DXGI_PRESENT(0)).ok() }
    }
}

/// Une création réussie rend toujours un objet ; l'inverse est traité en erreur.
fn made<T>(object: Option<T>) -> Result<T> {
    object.ok_or_else(|| E_FAIL.into())
}

fn count(value: usize) -> Result<u32> {
    u32::try_from(value).map_err(|_| E_FAIL.into())
}

/// Zone visible en pixels, `None` si elle est vide.
fn scissor(clip: Rect, pixels_per_point: f32, size: [u32; 2]) -> Option<RECT> {
    let pixel = |value: f32, side: u32| (value * pixels_per_point).round().clamp(0.0, side as f32);
    let area = RECT {
        left: pixel(clip.min.x, size[0]) as i32,
        top: pixel(clip.min.y, size[1]) as i32,
        right: pixel(clip.max.x, size[0]) as i32,
        bottom: pixel(clip.max.y, size[1]) as i32,
    };
    (area.left < area.right && area.top < area.bottom).then_some(area)
}

fn sampling(options: TextureOptions) -> D3D11_SAMPLER_DESC {
    let filter: D3D11_FILTER = match (options.minification, options.magnification) {
        (TextureFilter::Linear, TextureFilter::Linear) => D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
        (TextureFilter::Linear, TextureFilter::Nearest) => D3D11_FILTER_MIN_LINEAR_MAG_MIP_POINT,
        (TextureFilter::Nearest, TextureFilter::Linear) => {
            D3D11_FILTER_MIN_POINT_MAG_LINEAR_MIP_POINT
        }
        (TextureFilter::Nearest, TextureFilter::Nearest) => D3D11_FILTER_MIN_MAG_MIP_POINT,
    };
    let wrap = match options.wrap_mode {
        TextureWrapMode::ClampToEdge => D3D11_TEXTURE_ADDRESS_CLAMP,
        TextureWrapMode::Repeat => D3D11_TEXTURE_ADDRESS_WRAP,
        TextureWrapMode::MirroredRepeat => D3D11_TEXTURE_ADDRESS_MIRROR,
    };
    D3D11_SAMPLER_DESC {
        Filter: filter,
        AddressU: wrap,
        AddressV: wrap,
        AddressW: wrap,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MaxLOD: D3D11_FLOAT32_MAX,
        ..Default::default()
    }
}

/// Compile une fonction de [`SHADERS`] avec d3dcompiler_47.dll, prise dans System32 et chargée
/// seulement ici : l'affichage normal n'en dépend pas.
fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let mut code = None;
    // SAFETY: nom constant terminé par NUL ; la signature est celle de d3dcompiler.h ; source et
    // sorties locales. Le code rendu est copié avant d'être libéré.
    unsafe {
        let module = LoadLibraryExW(w!("d3dcompiler_47.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let function = GetProcAddress(module, s!("D3DCompile")).ok_or_else(Error::from_thread)?;
        let compile =
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Compile>(function);
        compile(
            SHADERS.as_ptr().cast(),
            SHADERS.len(),
            PCSTR::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            entry,
            target,
            0,
            0,
            &mut code,
            std::ptr::null_mut(),
        )
        .ok()?;
        let code: ID3DBlob = made(code)?;
        let start = code.GetBufferPointer().cast::<u8>();
        Ok(std::slice::from_raw_parts(start, code.GetBufferSize()).to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Color32, ColorImage, Mesh, pos2, vec2};
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
        D3D11_USAGE_STAGING,
    };

    const SIZE: [u32; 2] = [64, 32];

    /// Dessine hors écran et relit les pixels.
    fn pixels(
        painter: &mut Painter,
        primitives: &[ClippedPrimitive],
        textures: TexturesDelta,
    ) -> Vec<[u8; 4]> {
        let description = D3D11_TEXTURE2D_DESC {
            Width: SIZE[0],
            Height: SIZE[1],
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let reading = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..description
        };
        let (mut image, mut copy, mut view) = (None, None, None);
        // SAFETY: ressources du même appareil ; la lecture suit le pas de ligne annoncé.
        unsafe {
            painter
                .device
                .CreateTexture2D(&description, None, Some(&mut image))
                .unwrap();
            painter
                .device
                .CreateTexture2D(&reading, None, Some(&mut copy))
                .unwrap();
            let (image, copy) = (image.unwrap(), copy.unwrap());
            painter
                .device
                .CreateRenderTargetView(&image, None, Some(&mut view))
                .unwrap();
            let black = [0.0, 0.0, 0.0, 1.0];
            painter
                .draw(&view.unwrap(), SIZE, 2.0, black, primitives, textures)
                .unwrap();
            painter.context.CopyResource(&copy, &image);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            painter
                .context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))
                .unwrap();
            let mut out = Vec::new();
            for y in 0..SIZE[1] as usize {
                let line = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                for x in 0..SIZE[0] as usize {
                    out.push(line.add(x * 4).cast::<[u8; 4]>().read());
                }
            }
            painter.context.Unmap(&copy, 0);
            out
        }
    }

    /// Rendu réel par Windows, sans carte graphique ni fenêtre : couleur, zone visible, échelle,
    /// transparence, et texture modifiée en partie.
    #[test]
    fn the_basic_display_draws_what_egui_asks() {
        let mut painter = Painter::new().unwrap();
        let id = TextureId::Managed(0);
        let square = |rect: Rect, clip: Rect, color: Color32| {
            let mut mesh = Mesh::with_texture(id);
            mesh.add_rect_with_uv(
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                color,
            );
            ClippedPrimitive {
                clip_rect: clip,
                primitive: Primitive::Mesh(mesh),
            }
        };
        let all = Rect::from_min_size(pos2(0.0, 0.0), vec2(32.0, 16.0));
        let left = Rect::from_min_size(pos2(0.0, 0.0), vec2(16.0, 16.0));
        let right = Rect::from_min_size(pos2(16.0, 0.0), vec2(16.0, 16.0));
        let mut textures = TexturesDelta::default();
        let white = ColorImage::filled([2, 2], Color32::WHITE);
        textures.set.insert(
            id,
            [ImageDelta::full(white, TextureOptions::NEAREST)]
                .into_iter()
                .collect(),
        );
        let drawn = pixels(
            &mut painter,
            &[
                square(all, left, Color32::RED),
                square(right, all, Color32::from_rgba_premultiplied(0, 128, 0, 128)),
            ],
            textures,
        );
        let at = |pixels: &[[u8; 4]], x: usize, y: usize| pixels[y * SIZE[0] as usize + x];
        assert_eq!(at(&drawn, 0, 0), [255, 0, 0, 255]);
        assert_eq!(
            at(&drawn, 31, 31),
            [255, 0, 0, 255],
            "bord de la zone visible"
        );
        assert_eq!(
            at(&drawn, 32, 0),
            [0, 128, 0, 255],
            "transparence sur fond noir"
        );

        // Seule la colonne de droite de la texture devient noire.
        let mut textures = TexturesDelta::default();
        let black = ColorImage::filled([1, 2], Color32::BLACK);
        textures.set.insert(
            id,
            [ImageDelta::partial([1, 0], black, TextureOptions::NEAREST)]
                .into_iter()
                .collect(),
        );
        let drawn = pixels(&mut painter, &[square(all, all, Color32::BLUE)], textures);
        assert_eq!(at(&drawn, 10, 10), [0, 0, 255, 255]);
        assert_eq!(at(&drawn, 50, 10), [0, 0, 0, 255]);
    }

    #[test]
    fn an_empty_area_is_not_drawn() {
        let rect = |a: f32, b: f32| Rect::from_min_max(pos2(a, 0.0), pos2(b, 10.0));
        assert!(scissor(rect(5.0, 5.0), 1.0, SIZE).is_none());
        assert!(scissor(rect(100.0, 200.0), 1.0, SIZE).is_none());
        let area = scissor(rect(-5.0, 500.0), 2.0, SIZE).unwrap();
        assert_eq!((area.left, area.right, area.bottom), (0, 64, 20));
    }
}
