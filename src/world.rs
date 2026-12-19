//! Two-level acceleration. Primary rays always target their designated pair.
//! AO may see neighbours from any set, with a bounded search around each hit.
use crate::bvh::Tree;
use crate::mesh::IndexedMesh;
use glam::{Vec3, Vec3A as V};
use rayon::prelude::*;

struct Cluster {
    lo: V,
    hi: V,
    skip: usize,
    leaf: Option<usize>,
}

pub struct World<'a> {
    pub trees: Vec<Tree<'a>>,
    nodes: Vec<Cluster>,
}

impl<'a> World<'a> {
    pub fn new(high: &'a [IndexedMesh], reach: Option<f32>) -> Self {
        let trees: Vec<_> = high.par_iter().map(|m| Tree::new(m, reach)).collect();
        let mut nodes = Vec::new();
        if trees.len() > 1 {
            let mut ids: Vec<_> = (0..trees.len()).collect();
            split(&trees, &mut ids, &mut nodes);
        }
        Self { trees, nodes }
    }

    #[cfg(bake_gpu)]
    pub(crate) fn gpu_clusters(&self, roots: &[u32]) -> Vec<crate::gpu::Cluster> {
        self.nodes
            .iter()
            .map(|n| crate::gpu::Cluster {
                lo: n.lo.to_array(),
                hi: n.hi.to_array(),
                skip: n.skip as u32,
                root: n.leaf.map_or(u32::MAX, |i| roots[i]),
            })
            .collect()
    }
}

fn split(trees: &[Tree], ids: &mut [usize], nodes: &mut Vec<Cluster>) {
    let (mut lo, mut hi) = (V::splat(f32::INFINITY), V::splat(f32::NEG_INFINITY));
    for &i in ids.iter() {
        let (a, b) = trees[i].bounds();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    let root = nodes.len();
    nodes.push(Cluster {
        lo,
        hi,
        skip: 0,
        leaf: (ids.len() == 1).then_some(ids[0]),
    });
    if ids.len() > 1 {
        let d = hi - lo;
        let axis = if d.x >= d.y && d.x >= d.z {
            0
        } else if d.y >= d.z {
            1
        } else {
            2
        };
        let key = |i: usize| {
            let (a, b) = trees[i].bounds();
            a[axis] + b[axis]
        };
        let middle = ids.len() / 2;
        ids.select_nth_unstable_by(middle, |a, b| key(*a).total_cmp(&key(*b)).then(a.cmp(b)));
        let (left, right) = ids.split_at_mut(middle);
        split(trees, left, nodes);
        split(trees, right, nodes);
    }
    nodes[root].skip = nodes.len();
}

#[derive(Default)]
pub struct Neighbours {
    anchor: Option<Vec3>,
    members: Vec<usize>,
}
impl Neighbours {
    pub fn query(&mut self, world: &World, pos: Vec3, distance: f32) -> &[usize] {
        if world.trees.len() == 1 {
            return &[0];
        }
        // While the origin remains in this half-radius box, a ray endpoint
        // stays in the box expanded by one full AO radius.
        if self
            .anchor
            .is_none_or(|p| (p - pos).abs().max_element() > distance * 0.5)
        {
            self.anchor = Some(pos);
            self.members.clear();
            let p = V::from(pos);
            let reach = V::splat(distance * 1.501) + p.abs() * f32::EPSILON * 4.;
            let mut i = 0;
            while i < world.nodes.len() {
                let n = &world.nodes[i];
                if (n.lo - (p + reach)).max((p - reach) - n.hi).max_element() > 0. {
                    i = n.skip;
                } else {
                    if let Some(id) = n.leaf {
                        self.members.push(id);
                    }
                    i += 1;
                }
            }
        }
        &self.members
    }
}
