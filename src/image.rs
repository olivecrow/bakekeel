//! Only selected channels and one coverage flag survive rasterization.
//! Store 16-bit channels directly in PNG byte order, without an RGB8 intermediate.
use crate::{render::Coverage, *};
use std::io::{BufWriter, Write};

#[derive(Clone, Copy)]
pub(super) struct Format {
    pub stride: usize,
    pub step: usize,
    pub normal_ts: usize,
    pub normal_os: usize,
    pub normal_ws: usize,
    pub id: usize,
    pub position: usize,
    pub height: usize,
    pub bent_normal: usize,
    pub opacity: usize,
    pub ao: usize,
    pub curvature: usize,
    pub thickness: usize,
}
impl Format {
    pub fn new(p: &Params) -> Self {
        let step = p.bit_depth as usize / 8;
        let mut stride = 1;
        let mut allocate = |map, components| {
            if !p.maps.contains(&map) {
                return 0;
            }
            let offset = stride;
            stride += components * step;
            offset
        };
        Self {
            normal_ts: allocate(Map::NormalTs, 3),
            normal_os: allocate(Map::NormalOs, 3),
            normal_ws: allocate(Map::NormalWs, 3),
            id: allocate(Map::Id, 3),
            position: allocate(Map::Position, 3),
            height: allocate(Map::Height, 1),
            bent_normal: allocate(Map::BentNormal, 3),
            opacity: allocate(Map::Opacity, 1),
            ao: allocate(Map::Ao, 1),
            curvature: allocate(Map::Curvature, 1),
            thickness: allocate(Map::Thickness, 1),
            stride,
            step,
        }
    }
    #[inline]
    pub fn write(self, dst: &mut [u8], offset: usize, value: f32) {
        let x = value.clamp(0., 1.);
        if self.step == 1 {
            dst[offset] = (x * 255.).round() as u8;
        } else {
            dst[offset..offset + 2].copy_from_slice(&((x * 65535.).round() as u16).to_be_bytes());
        }
    }
    fn offset(self, source: Source) -> usize {
        match source {
            Source::R => self.normal_ts,
            Source::G => self.normal_ts + self.step,
            Source::B => self.normal_ts + 2 * self.step,
            Source::OsR => self.normal_os,
            Source::OsG => self.normal_os + self.step,
            Source::OsB => self.normal_os + 2 * self.step,
            Source::WsR => self.normal_ws,
            Source::WsG => self.normal_ws + self.step,
            Source::WsB => self.normal_ws + 2 * self.step,
            Source::IdR => self.id,
            Source::IdG => self.id + self.step,
            Source::IdB => self.id + 2 * self.step,
            Source::PositionR => self.position,
            Source::PositionG => self.position + self.step,
            Source::PositionB => self.position + 2 * self.step,
            Source::Height => self.height,
            Source::BentR => self.bent_normal,
            Source::BentG => self.bent_normal + self.step,
            Source::BentB => self.bent_normal + 2 * self.step,
            Source::Opacity => self.opacity,
            Source::Ao => self.ao,
            Source::Curvature => self.curvature,
            Source::Thickness => self.thickness,
        }
    }
}

pub(super) struct Image {
    pub format: Format,
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
    pub coverage: Coverage,
}

struct DigestWriter {
    out: BufWriter<fs::File>,
    hash: Sha256,
    bytes: u64,
}
impl Write for DigestWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let n = self.out.write(data)?;
        self.hash.update(&data[..n]);
        self.bytes += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

impl Image {
    // Each layout can repeat or rearrange source channels. Use a bounded output buffer and stream large images.
    pub fn save(&self, path: &Path, layout: &Layout, cancel: &AtomicBool) -> Result<(u64, String)> {
        let f = self.format;
        let mut output = DigestWriter {
            out: BufWriter::new(fs::File::create_new(path).map_err(io)?),
            hash: Sha256::new(),
            bytes: 0,
        };
        let mut enc = png::Encoder::new(&mut output, self.width as u32, self.height as u32);
        enc.set_color(color(layout.channels.len()));
        enc.set_depth(if f.step == 1 {
            png::BitDepth::Eight
        } else {
            png::BitDepth::Sixteen
        });
        enc.set_compression(png::Compression::Fastest);
        let mut writer = enc.write_header().map_err(io)?;
        let channels: Vec<_> = layout
            .channels
            .iter()
            .map(|c| match c {
                Channel::Constant(x) => (0, if *x == 0 { 0 } else { 255 }),
                Channel::Plain(s) => (f.offset(*s), 0),
                Channel::Modified { source, invert } => {
                    (f.offset(*source), if *invert { 255 } else { 0 })
                }
            })
            .collect();
        let len = channels.len() * f.step;
        // Preserve the original encoder's exact bytes for small 8-bit jobs.
        let size = self.width * self.height * len;
        let small = f.step == 1 && size <= 1024 * 1024;
        let mut packed = Vec::with_capacity(if small { size } else { 0 });
        let mut stream = if small {
            None
        } else {
            Some(writer.stream_writer_with_size(64 * 1024).map_err(io)?)
        };
        let mut row = vec![0u8; self.width * len];
        let start = channels[0].0;
        let contiguous = start != 0
            && channels
                .iter()
                .enumerate()
                .all(|(i, &(s, x))| s == start + i * f.step && x == 0);
        for bytes in self.data.chunks_exact(self.width * f.stride) {
            cancelled(cancel)?;
            let pixels = bytes.chunks_exact(f.stride).zip(row.chunks_exact_mut(len));
            if contiguous {
                for (src, dst) in pixels {
                    dst.copy_from_slice(&src[start..start + len]);
                }
            } else {
                for (src, dst) in pixels {
                    for (ch, &(offset, xor)) in dst.chunks_exact_mut(f.step).zip(&channels) {
                        if offset == 0 {
                            ch.fill(xor);
                        } else {
                            for (v, &x) in ch.iter_mut().zip(&src[offset..]) {
                                *v = x ^ xor;
                            }
                        }
                    }
                }
            }
            if let Some(ref mut stream) = stream {
                stream.write_all(&row).map_err(io)?;
            } else {
                packed.extend_from_slice(&row);
            }
        }
        if let Some(s) = stream.take() {
            s.finish().map_err(io)?;
        }
        drop(stream);
        if small {
            writer.write_image_data(&packed).map_err(io)?;
        }
        writer.finish().map_err(io)?;
        output.flush().map_err(io)?;
        Ok((output.bytes, format!("{:x}", output.hash.finalize())))
    }

    // Recycle a short ring of squared distances. A target row can only be
    // reached by sources within radius rows. Preserve the original y/x tie order.
    pub fn dilate(&mut self, r: usize, cancel: &AtomicBool) -> Result<()> {
        if r == 0 {
            return Ok(());
        }
        let (w, h, b) = (self.width, self.height, self.format.stride);
        let span = 2 * r + 1;
        let mut distances = vec![u16::MAX; span * w];
        let px = &mut self.data;
        for y in 0..h {
            cancelled(cancel)?;
            let next = (y + r) % span * w;
            distances[next..next + w].fill(u16::MAX);
            for x in 0..w {
                let i = (y * w + x) * b;
                if px[i] == 0 {
                    continue;
                }
                if (x == 0 || px[i - b] != 0)
                    && (x + 1 == w || px[i + b] != 0)
                    && (y == 0 || px[i - w * b] != 0)
                    && (y + 1 == h || px[i + w * b] != 0)
                {
                    continue;
                }
                for v in y.saturating_sub(r)..=(y + r).min(h - 1) {
                    let dy2 = y.abs_diff(v).pow(2);
                    let row = &mut distances[(v % span) * w..][..w];
                    for (u, distance) in row
                        .iter_mut()
                        .enumerate()
                        .take((x + r + 1).min(w))
                        .skip(x.saturating_sub(r))
                    {
                        let j = (v * w + u) * b;
                        let d = (x.abs_diff(u).pow(2) + dy2) as u16;
                        if px[j] == 0 && d < *distance && d <= (r * r) as u16 {
                            px.copy_within(i + 1..i + b, j + 1);
                            *distance = d;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
