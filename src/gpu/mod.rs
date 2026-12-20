//! A job uploads each High hierarchy once. Low faces change per set, bins
//! per band. Only sums and coverage counters cross back to the host.
mod d3d;
mod device;
#[cfg(bake_dxr)]
mod dxr;
pub(crate) mod relief;

use crate::{bvh::PATCH_SIZE, world::World, *};
use bytemuck::{Pod, Zeroable};
pub(crate) use device::Compute;
use device::Readback;
use windows::Win32::Graphics::Direct3D11::D3D11_REQ_BUFFER_RESOURCE_TEXEL_COUNT_2_TO_EXP;

fn capacity<T>(count: usize) -> Result<()> {
    // A structured buffer has an element limit and a 32-bit byte width.
    // Each device also validates its own allocation budget.
    if count > 1usize << D3D11_REQ_BUFFER_RESOURCE_TEXEL_COUNT_2_TO_EXP
        || count > u32::MAX as usize / size_of::<T>()
    {
        return Err(fail(
            1,
            "GPU_LIMIT",
            "Scene exceeds the GPU buffer limits. Use params.backend=cpu.",
        ));
    }
    Ok(())
}

// These repr(C) arrays match StructuredBuffer records in bake.hlsl. Pod
// rejects implicit padding. Constant-buffer rows are explicitly 16 bytes.
type V = [f32; 3];
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Node {
    pub lo: V,
    pub skip: u32,
    pub hi: V,
    pub first: u32,
    pub axis: V,
    pub sine: f32,
    pub end: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Triangle {
    pub a: V,
    pub group: u32,
    pub e: V,
    pub f: V,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Patch {
    pub lo: V,
    pub hi: V,
    pub sine: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Cluster {
    pub lo: V,
    pub skip: u32,
    pub hi: V,
    pub root: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Low {
    pub p: [V; 3],
    pub n: [V; 3],
    pub t: [V; 3],
    pub aux: [V; 3],
    pub sign: f32,
    pub root: u32,
    pub object: u32,
    pub flags: u32,
    pub component: u32,
    pub origin: [f32; 2],
    pub du: [f32; 2],
    pub dv: [f32; 2],
    pub bounds: [u32; 4],
}

// Each plane has one 12-byte block per pixel. The first plane holds
// coverage. Only requested data planes follow it, in the order below.
type Block = [u32; 3];
const TANGENT: u32 = 1;
const OBJECT: u32 = 2;
const SCALARS: u32 = 4;

#[derive(Clone, Copy)]
pub(crate) struct Band<'a> {
    pub coverage: &'a [Block],
    pub normal_ts: &'a [V],
    pub normal_os: &'a [V],
    pub scalars: &'a [V],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Constants {
    width: u32,
    height: u32,
    y0: u32,
    pixels: u32,
    axis: u32,
    rays: u32,
    planes: u32,
    clusters: u32,
    front: f32,
    rear: f32,
    reach: f32,
    radius: f32,
    range: f32,
    bias: f32,
    patch_size: u32,
    offset: u32,
}

impl Constants {
    fn plane_count(&self) -> usize {
        1 + self.planes.count_ones() as usize
    }

    fn band<'a>(&self, blocks: &'a [Block], pixels: usize) -> Band<'a> {
        let mut planes = blocks.chunks_exact(pixels);
        let coverage = planes.next().unwrap();
        let mut take = |flag| -> &'a [V] {
            if self.planes & flag == 0 {
                &[]
            } else {
                bytemuck::cast_slice(planes.next().unwrap())
            }
        };
        Band {
            coverage,
            normal_ts: take(TANGENT),
            normal_os: take(OBJECT),
            scalars: take(SCALARS),
        }
    }
}

pub(crate) struct Session {
    compute: Compute,
    settings: Constants,
    roots: Vec<u32>,
    batch: usize,
}

impl Session {
    pub fn name(&self) -> &str {
        self.compute.name()
    }
    pub fn api(&self) -> GpuApi {
        self.compute.api()
    }
    pub fn fallback(&self) -> Option<DxrFallback> {
        self.compute.fallback().filter(|_| self.settings.rays > 0)
    }
    pub fn finish(mut self) -> Compute {
        self.compute.clear();
        self.compute.trim();
        self.compute
    }
    pub fn new(
        mut compute: Compute,
        world: &World,
        normal_to_object: &[glam::Mat3],
        p: &Params,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        let trees = &world.trees;
        let nodes = trees.iter().map(|t| t.gpu_nodes(0, 0).len()).sum::<usize>();
        let tris = trees.iter().map(|t| t.gpu_triangles().len()).sum::<usize>();
        capacity::<Node>(nodes)?;
        capacity::<Triangle>(tris)?;
        capacity::<Cluster>((trees.len() * 2).saturating_sub(1))?;
        compute.bind();
        cancelled(cancel)?;
        let mut roots = Vec::with_capacity(trees.len());
        if !trees.is_empty() {
            // Release each packing vector before preparing the next upload.
            {
                let mut data = Vec::with_capacity(nodes);
                let mut first = 0;
                for tree in trees {
                    let root = data.len() as u32;
                    roots.push(root);
                    data.extend(tree.gpu_nodes(root, first));
                    first += tree.gpu_triangles().len() as u32;
                }
                compute.input(0, &data)?;
            }
            cancelled(cancel)?;
            {
                let mut data = Vec::with_capacity(tris);
                for tree in trees {
                    data.extend(tree.gpu_triangles());
                }
                compute.triangles(&data, cancel)?;
            }
            cancelled(cancel)?;
            {
                let mut data = Vec::with_capacity(tris);
                for tree in trees {
                    data.extend(tree.gpu_normals(false));
                }
                compute.input(2, &data)?;
            }
            if p.mode == BakeMode::HighToLow && p.adjusts_normals() {
                cancelled(cancel)?;
                let mut data = Vec::with_capacity(tris);
                for tree in trees {
                    data.extend(tree.gpu_normals(true));
                }
                compute.input(11, &data)?;
            }
        }
        let clusters = if trees.len() > 1 {
            let data = world.gpu_clusters(&roots);
            compute.input(3, &data)?;
            data.len() as u32
        } else {
            0
        };
        let ao = p.maps.contains(&Map::Ao);
        let patch_size = if ao && trees.len() == 1 && trees[0].gpu_patches().len() != 0 {
            compute.input(4, &trees[0].gpu_patches().collect::<Vec<_>>())?;
            PATCH_SIZE
        } else {
            0
        };
        if ao {
            cancelled(cancel)?;
            let dirs: Vec<_> = render::directions(p).map(|d| d.to_array()).collect();
            compute.input(5, &dirs)?;
        }
        if normal_to_object.iter().any(|m| *m != glam::Mat3::IDENTITY) {
            let axes: Vec<_> = normal_to_object
                .iter()
                .map(|m| m.to_cols_array_2d())
                .collect();
            compute.input(10, &axes)?;
        }
        let [width, height] = p.resolution_px;
        let distance =
            |map, v: Option<f32>| v.filter(|_| p.maps.contains(&map)).unwrap_or_default();
        let settings = Constants {
            width,
            height,
            y0: 0,
            pixels: 0,
            axis: p.samples_per_axis,
            rays: if ao { p.ao_rays.unwrap() } else { 0 },
            planes: p.maps.iter().try_fold(0, |bits, map| {
                Ok(bits
                    | match map {
                        Map::NormalTs => TANGENT,
                        Map::NormalOs => OBJECT,
                        Map::Ao | Map::Curvature | Map::Thickness => SCALARS,
                        _ => {
                            return Err(invalid(
                                "GPU_MAP_UNSUPPORTED",
                                "Use backend cpu for this map",
                            ));
                        }
                    })
            })?,
            clusters,
            front: p.front_m,
            rear: p.rear_m,
            reach: distance(Map::Ao, p.ao_distance_m),
            radius: distance(Map::Curvature, p.curvature_radius_m),
            range: distance(Map::Thickness, p.thickness_range_m),
            bias: BIAS,
            patch_size,
            offset: 0,
        };
        let rays = settings.rays
            + 1
            + 4 * u32::from(settings.radius > 0.)
            + u32::from(settings.range > 0.);
        // Bound both readback traffic and dispatch length as ray counts grow.
        let samples = settings.axis.pow(2) as usize;
        let group = 64 / samples;
        let groups = ((8 << 20) / (rays as usize * samples * group)).clamp(1, 65535);
        let batch = groups * group;
        Ok(Self {
            compute,
            settings,
            roots,
            batch,
        })
    }

    pub fn root(&self, pair: usize) -> u32 {
        if self.roots.is_empty() {
            0
        } else {
            self.roots[pair]
        }
    }

    pub fn begin_set(&self, count: usize, low: impl Iterator<Item = Low>) -> Result<Set<'_>> {
        capacity::<Low>(count)?;
        let data: Vec<_> = low.collect();
        self.compute.input(6, &data)?;
        let width = self.settings.width as usize;
        // Stay within the original 9 MiB per buffer even with both normals and scalars.
        let budget = (9 << 20) / (self.settings.plane_count() * size_of::<Block>());
        let max_rows = (self.batch * 4).min(256 << 10).min(budget) / width;
        // When a full tile exceeds the ray budget, finish part of a tile
        // at a time. Sub-tile bands always divide the 16-row tile evenly.
        let rows = if max_rows < 16 {
            1 << max_rows.max(1).ilog2()
        } else {
            (max_rows / 16).min(16) * 16
        };
        let output = self.compute.output(
            self.settings.plane_count() * width * rows.min(self.settings.height as usize),
        )?;
        Ok(Set {
            session: self,
            rows,
            output,
        })
    }
}

pub(crate) struct Set<'a> {
    session: &'a Session,
    pub rows: usize,
    output: Readback<'a>,
}

impl Set<'_> {
    pub fn submit(
        &mut self,
        y0: usize,
        rows: usize,
        bins: &[Vec<usize>],
        cancel: &AtomicBool,
    ) -> Result<()> {
        let mut s = self.session.settings;
        s.y0 = y0 as u32;
        let pixels = rows * s.width as usize;
        s.pixels = pixels as u32;
        let count = bins.iter().map(Vec::len).sum();
        if count == 0 {
            return Ok(());
        }
        capacity::<u32>(count)?;
        let mut ids = Vec::with_capacity(count);
        let mut ranges = Vec::with_capacity(bins.len());
        for bin in bins {
            let first = ids.len() as u32;
            ids.extend(bin.iter().map(|i| *i as u32));
            ranges.push([first, ids.len() as u32]);
        }
        self.session.compute.input(7, &ranges)?;
        self.session.compute.input(8, &ids)?;
        let batch = self.session.batch;
        for offset in (0..pixels).step_by(batch) {
            cancelled(cancel)?;
            if offset != 0 && offset.is_multiple_of(4 * batch) {
                self.output.wait(cancel)?;
            }
            s.offset = offset as u32;
            self.output.dispatch(
                &s,
                (pixels - offset)
                    .min(batch)
                    .div_ceil(64 / s.axis.pow(2) as usize) as u32,
            );
        }
        // Start the next band before the host filters this one's results.
        self.output.launch()
    }
    pub fn copy(&mut self) -> Result<()> {
        self.output.copy()
    }
    pub fn read<R>(
        &mut self,
        pixels: usize,
        process: impl FnOnce(Band<'_>) -> Result<R>,
    ) -> Result<R> {
        let settings = &self.session.settings;
        self.output.read(settings.plane_count() * pixels, |blocks| {
            process(settings.band(blocks, pixels))
        })
    }
}
