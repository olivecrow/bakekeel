#[cfg(all(windows, feature = "gpu"))]
const PASSES: [&str; 7] = [
    "begin",
    "seed",
    "product",
    "alpha",
    "residual",
    "beta",
    "direction",
];

fn main() {
    println!("cargo::rustc-check-cfg=cfg(bake_gpu)");
    println!("cargo::rustc-check-cfg=cfg(bake_dxr)");
    println!("cargo::rerun-if-changed=src/gpu/bake.hlsl");
    println!("cargo::rerun-if-changed=src/gpu/relief.hlsl");
    #[cfg(all(windows, feature = "gpu"))]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        compile("bake", "bake", "bake");
        for entry in PASSES {
            compile("relief", entry, &format!("relief_{entry}"));
        }
        println!("cargo::rustc-cfg=bake_gpu");
        #[cfg(feature = "dxr")]
        compile_dxr();
    }
}

// Compile the compute shader once on a Windows build host. Neither a shader
// compiler nor an initialized GPU is needed for CLI discovery or CPU jobs.
#[cfg(all(windows, feature = "gpu"))]
fn compile(file: &str, entry: &str, output: &str) {
    use std::{path::PathBuf, slice};
    use windows::{
        Win32::Graphics::Direct3D::{Fxc::*, ID3DBlob},
        core::{PCSTR, s},
    };
    fn bytes(blob: &ID3DBlob) -> &[u8] {
        // SAFETY: The blob owns its byte range for the lifetime of this borrow.
        unsafe { slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
    }
    let source = std::fs::read(format!("src/gpu/{file}.hlsl")).unwrap();
    let file_name = std::ffi::CString::new(format!("{file}.hlsl")).unwrap();
    let function = std::ffi::CString::new(entry).unwrap();
    let (mut code, mut errors) = (None, None);
    // SAFETY: Source and output slots stay valid throughout this synchronous call.
    let status = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::from_raw(file_name.as_ptr().cast()),
            None,
            None,
            PCSTR::from_raw(function.as_ptr().cast()),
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
    std::fs::write(dir.join(format!("{output}.cso")), bytes(&code.unwrap())).unwrap();
}

// SDK tools are often installed outside PATH. Never require a compiler on
// the machine that runs the resulting binary.
#[cfg(all(windows, feature = "dxr"))]
fn compile_dxr() {
    use std::{env, path::PathBuf, process::Command};
    for key in ["BAKEKEEL_DXC", "PATH", "WindowsSdkDir", "ProgramFiles(x86)"] {
        println!("cargo::rerun-if-env-changed={key}");
    }
    let explicit = env::var_os("BAKEKEEL_DXC").map(PathBuf::from);
    let on_path = || {
        env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute())
            .map(|p| p.join("dxc.exe"))
            .find(|p| p.is_file())
    };
    let sdk = || {
        let roots = [
            env::var_os("WindowsSdkDir").map(PathBuf::from),
            env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Windows Kits/10")),
        ];
        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else if cfg!(target_arch = "x86") {
            "x86"
        } else {
            "x64"
        };
        roots
            .into_iter()
            .flatten()
            .filter_map(|p| p.join("bin").read_dir().ok())
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let version = entry
                    .file_name()
                    .to_str()?
                    .split('.')
                    .map(str::parse::<u32>)
                    .collect::<Result<Vec<_>, _>>()
                    .ok()?;
                let path = entry.path().join(arch).join("dxc.exe");
                path.is_file().then_some((version, path))
            })
            .max()
            .map(|(_, path)| path)
    };
    let Some(dxc) = explicit.or_else(on_path).or_else(sdk) else {
        println!(
            "cargo::warning=DXC not found. Building the D3D11 GPU path only. Set BAKEKEEL_DXC to the Windows SDK dxc.exe to enable DXR."
        );
        return;
    };
    println!("cargo::rerun-if-changed={}", dxc.display());
    let compile = |file: &str, entry: &str, output: &str| {
        let shader = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{output}.dxil"));
        let status = Command::new(&dxc)
            .args([
                "-T",
                "cs_6_5",
                "-E",
                entry,
                "-O3",
                "-Gis",
                "-WX",
                "-D",
                "BAKE_DXR=1",
                &format!("src/gpu/{file}.hlsl"),
                "-Fo",
            ])
            .arg(shader)
            .status()
            .unwrap_or_else(|e| panic!("Could not run {}: {e}", dxc.display()));
        assert!(
            status.success(),
            "Could not compile the DXR shader. Select a recent dxc.exe with BAKEKEEL_DXC or build with --no-default-features --features gpu."
        );
    };
    compile("bake", "bake", "bake");
    for entry in PASSES {
        compile("relief", entry, &format!("relief_{entry}"));
    }
    println!("cargo::rustc-cfg=bake_dxr");
}
