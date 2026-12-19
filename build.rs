fn main() {
    println!("cargo::rustc-check-cfg=cfg(bake_gpu)");
    println!("cargo::rerun-if-changed=src/gpu/bake.hlsl");
    #[cfg(all(windows, feature = "gpu"))]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        compile();
        println!("cargo::rustc-cfg=bake_gpu");
    }
}

// Compile the compute shader once on a Windows build host. Neither a shader
// compiler nor an initialized GPU is needed for CLI discovery or CPU jobs.
#[cfg(all(windows, feature = "gpu"))]
fn compile() {
    use std::{path::PathBuf, slice};
    use windows::{
        Win32::Graphics::Direct3D::{Fxc::*, ID3DBlob},
        core::s,
    };
    fn bytes(blob: &ID3DBlob) -> &[u8] {
        // SAFETY: The blob owns its byte range for the lifetime of this borrow.
        unsafe { slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
    }
    let source = std::fs::read("src/gpu/bake.hlsl").unwrap();
    let (mut code, mut errors) = (None, None);
    // SAFETY: Source and output slots stay valid throughout this synchronous call.
    let status = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            s!("bake.hlsl"),
            None,
            None,
            s!("bake"),
            s!("cs_5_0"),
            D3DCOMPILE_IEEE_STRICTNESS
                | D3DCOMPILE_OPTIMIZATION_LEVEL3
                | D3DCOMPILE_WARNINGS_ARE_ERRORS,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Some(log) = errors {
        let message = String::from_utf8_lossy(bytes(&log));
        println!("cargo::warning={}", message.trim_end_matches('\0'));
    }
    status.expect("Could not compile BakeKeel shader");
    let dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(dir.join("bake.cso"), bytes(&code.unwrap())).unwrap();
}
