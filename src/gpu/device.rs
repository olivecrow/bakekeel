//! Select one device before uploading any scene. A failed device probe can
//! fall back. Once tracing starts, errors and cancellation stay on that path.
use super::*;

pub(crate) enum Compute {
    D3d11(d3d::Compute, Option<DxrFallback>),
    #[cfg(bake_dxr)]
    Dxr(Box<dxr::Compute>),
}

impl Compute {
    pub fn new(ao: bool) -> Result<Self> {
        if !ao && cfg!(bake_dxr) {
            return Ok(Self::D3d11(d3d::Compute::new()?, None));
        }
        #[cfg(bake_dxr)]
        return Self::with_dxr(dxr::Compute::new);
        #[cfg(not(bake_dxr))]
        Ok(Self::D3d11(
            d3d::Compute::new()?,
            Some(DxrFallback::NotBuilt),
        ))
    }

    #[cfg(bake_dxr)]
    fn with_dxr(probe: impl FnOnce() -> Result<dxr::Compute>) -> Result<Self> {
        match probe() {
            Ok(device) => Ok(Self::Dxr(Box::new(device))),
            Err(error) => {
                let reason = match error.code {
                    "GPU_UNAVAILABLE" => DxrFallback::Unavailable,
                    "GPU_ERROR" => DxrFallback::InitFailed,
                    _ => return Err(error),
                };
                let device = d3d::Compute::new().map_err(|e| {
                    fail(
                        e.exit,
                        e.code,
                        format!("{} (DXR probe: {})", e.message, error.message),
                    )
                })?;
                Ok(Self::D3d11(device, Some(reason)))
            }
        }
    }

    // A non-AO job skips the DXR probe. Never let such a cached D3D11
    // device prevent an AO job from probing, or retain two devices at once.
    pub fn supports(&self, ao: bool) -> bool {
        match self {
            Self::D3d11(_, reason) => {
                !ao || matches!(
                    reason,
                    Some(DxrFallback::NotBuilt | DxrFallback::Unavailable)
                )
            }
            #[cfg(bake_dxr)]
            Self::Dxr(_) => ao,
        }
    }

    pub fn api(&self) -> GpuApi {
        match self {
            Self::D3d11(..) => GpuApi::D3d11,
            #[cfg(bake_dxr)]
            Self::Dxr(_) => GpuApi::D3d12Dxr,
        }
    }
    pub fn fallback(&self) -> Option<DxrFallback> {
        match self {
            Self::D3d11(_, reason) => *reason,
            #[cfg(bake_dxr)]
            Self::Dxr(_) => None,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Self::D3d11(device, _) => &device.name,
            #[cfg(bake_dxr)]
            Self::Dxr(device) => &device.name,
        }
    }
    pub fn bind(&mut self) {
        match self {
            Self::D3d11(device, _) => device.bind(),
            #[cfg(bake_dxr)]
            Self::Dxr(_) => (),
        }
    }
    pub fn trim(&self) {
        match self {
            Self::D3d11(device, _) => device.trim(),
            #[cfg(bake_dxr)]
            Self::Dxr(_) => (),
        }
    }
    pub fn clear(&mut self) {
        match self {
            Self::D3d11(device, _) => device.clear(),
            #[cfg(bake_dxr)]
            Self::Dxr(device) => device.clear(),
        }
    }
    pub fn triangles(&self, values: &[Triangle], cancel: &AtomicBool) -> Result<()> {
        self.input(1, values)?;
        cancelled(cancel)?;
        #[cfg(bake_dxr)]
        if let Self::Dxr(device) = self {
            device.scene(values, cancel)?;
        }
        Ok(())
    }
    pub fn input<T: Pod>(&self, slot: u32, data: &[T]) -> Result<()> {
        match self {
            Self::D3d11(device, _) => device.input(slot, data),
            #[cfg(bake_dxr)]
            Self::Dxr(device) => device.input(slot, data),
        }
    }
    pub(super) fn output(&self, blocks: usize) -> Result<Readback<'_>> {
        match self {
            Self::D3d11(device, _) => device.output(blocks).map(Readback::D3d11),
            #[cfg(bake_dxr)]
            Self::Dxr(device) => device.output(blocks).map(Readback::Dxr),
        }
    }
}

pub(super) enum Readback<'a> {
    D3d11(d3d::Readback<'a>),
    #[cfg(bake_dxr)]
    Dxr(dxr::Readback<'a>),
}
impl Readback<'_> {
    pub fn dispatch(&mut self, settings: &Constants, groups: u32) {
        match self {
            Self::D3d11(b) => b.dispatch(settings, groups),
            #[cfg(bake_dxr)]
            Self::Dxr(b) => b.dispatch(settings, groups),
        }
    }
    pub fn wait(&mut self, cancel: &AtomicBool) -> Result<()> {
        match self {
            Self::D3d11(b) => b.wait(cancel),
            #[cfg(bake_dxr)]
            Self::Dxr(b) => b.wait(cancel),
        }
    }
    pub fn launch(&mut self) -> Result<()> {
        match self {
            Self::D3d11(_) => Ok(()), // immediate context
            #[cfg(bake_dxr)]
            Self::Dxr(b) => b.launch(),
        }
    }
    pub fn copy(&mut self) -> Result<()> {
        match self {
            Self::D3d11(b) => {
                b.copy();
                Ok(())
            }
            #[cfg(bake_dxr)]
            Self::Dxr(b) => b.copy(),
        }
    }
    pub fn read<R>(
        &mut self,
        blocks: usize,
        process: impl FnOnce(&[Block]) -> Result<R>,
    ) -> Result<R> {
        match self {
            Self::D3d11(b) => b.read(blocks, process),
            #[cfg(bake_dxr)]
            Self::Dxr(b) => b.read(blocks, process),
        }
    }
}

#[cfg(all(test, bake_dxr))]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D12::*;

    #[test]
    fn require_both_inline_queries_and_shader_model() {
        for (tier, model) in [
            (D3D12_RAYTRACING_TIER_NOT_SUPPORTED, D3D_SHADER_MODEL_6_5),
            (D3D12_RAYTRACING_TIER_1_0, D3D_SHADER_MODEL_6_5),
            (D3D12_RAYTRACING_TIER_1_1, D3D_SHADER_MODEL_6_4),
        ] {
            assert_eq!(
                dxr::required_features(tier, model).unwrap_err().code,
                "GPU_UNAVAILABLE"
            );
        }
        dxr::required_features(D3D12_RAYTRACING_TIER_1_1, D3D_SHADER_MODEL_6_5).unwrap();
        dxr::required_features(D3D12_RAYTRACING_TIER_1_1, D3D_SHADER_MODEL_6_6).unwrap();
    }

    #[test]
    fn do_not_retry_cancellation_or_scene_errors() {
        for code in ["CANCELLED", "GPU_LIMIT", "IO_ERROR"] {
            let e = Compute::with_dxr(|| Err(fail(1, code, "stop")));
            assert!(matches!(e, Err(Failure {code: c, ..}) if c == code));
        }
    }

    #[test]
    #[ignore = "requires hardware D3D11, simulates a DXR 1.0 capability report"]
    fn automatic_fallback_runs_a_complete_d3d11_job() {
        // Only the capabilities are substituted. Use the production selection,
        // real D3D11 shader, PNG writer and independent manifest checks.
        let device = Compute::with_dxr(|| {
            dxr::required_features(D3D12_RAYTRACING_TIER_1_0, D3D_SHADER_MODEL_6_5)?;
            dxr::Compute::new()
        })
        .unwrap();
        assert_eq!(device.api(), GpuApi::D3d11);
        assert_eq!(device.fallback(), Some(DxrFallback::Unavailable));
        let mut baker = Baker {
            device: Some(device),
        };
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        for file in ["high.obj", "low.obj", "bake_input.json"] {
            fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("examples")
                    .join(file),
                base.join(file),
            )
            .unwrap();
        }
        let mut q: Value = serde_json::from_str(include_str!("../../examples/job.json")).unwrap();
        q["params"]["resolution_px"] = json!([128, 128]);
        q["params"]["bit_depth"] = json!(16);
        q["params"]["backend"] = json!("gpu");
        let flag = AtomicBool::new(false);
        for dir in ["first", "second"] {
            if dir == "second" {
                q["params"]["maps"] = json!(["normal_ts", "normal_os", "ao"]);
                q["params"].as_object_mut().unwrap().remove("outputs");
            }
            q["output_dir"] = json!(dir);
            let (code, reply) = baker.job("run", q.to_string().as_bytes(), base, &flag);
            assert_eq!(code, 0, "{reply}");
            let m: Value =
                serde_json::from_slice(&fs::read(base.join(dir).join(BAKE_MANIFEST)).unwrap())
                    .unwrap();
            assert!(m["timings_ms"].get("gpu_init").is_none());
            assert_eq!(m["gpu_api"], "d3d11");
            assert_eq!(m["gpu_fallback"], "dxr_unavailable");
            assert_eq!(
                m["outputs"].as_array().unwrap().len(),
                if dir == "first" { 2 } else { 3 }
            );
            for file in [BAKE_MANIFEST, KEEL_MANIFEST] {
                let report = check_result(&base.join(dir).join(file), &flag).unwrap();
                for field in ["gpu_device", "gpu_api", "gpu_fallback"] {
                    assert_eq!(report[field], reply["result"][field]);
                    assert_eq!(report[field], m[field]);
                }
            }
        }
        drop(baker);
        let device =
            Compute::with_dxr(|| Err(fail(1, "GPU_ERROR", "pipeline unavailable"))).unwrap();
        assert_eq!(device.api(), GpuApi::D3d11);
        assert_eq!(device.fallback(), Some(DxrFallback::InitFailed));
        assert!(!device.supports(true)); // A transient error can be retried next time.
    }
}
