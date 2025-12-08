use inkwell::OptimizationLevel;
use inkwell::module::Module;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple,
};
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// Compile LLVM IR to ahead-of-time artifacts that can be consumed from C.
pub struct AOTCompiler {
    target_machine: TargetMachine,
    target_triple: TargetTriple,
}

impl AOTCompiler {
    /// Initialize LLVM targets and bind the compiler to a module.
    pub fn new(module: &Module) -> Result<Self, String> {
        Target::initialize_native(&InitializationConfig::default())
            .map_err(|e| format!("Failed to initialize native target: {}", e))?;

        let triple = TargetMachine::get_default_triple();
        let target = Target::from_triple(&triple)
            .map_err(|e| format!("Failed to create target from triple: {}", e))?;
        let cpu = TargetMachine::get_host_cpu_name();
        let features = TargetMachine::get_host_cpu_features();
        let target_machine = target
            .create_target_machine(
                &triple,
                &cpu.to_string(),
                &features.to_string(),
                OptimizationLevel::Default,
                RelocMode::PIC,
                CodeModel::Default,
            )
            .ok_or_else(|| "Failed to create target machine".to_string())?;

        module.set_triple(&triple);
        module.set_data_layout(&target_machine.get_target_data().get_data_layout());

        Ok(Self {
            target_machine,
            target_triple: triple,
        })
    }

    /// Write the LLVM module to an object file.
    pub fn write_object_file<'ctx, P: AsRef<Path>>(
        &self,
        module: &Module<'ctx>,
        path: P,
    ) -> Result<(), String> {
        self.target_machine
            .write_to_file(module, FileType::Object, path.as_ref())
            .map_err(|e| format!("Failed to write object file: {}", e))
    }

    /// Emit the module as bitcode so other toolchains (clang/llc) can consume it.
    pub fn write_bitcode<'ctx, P: AsRef<Path>>(
        &self,
        module: &Module<'ctx>,
        path: P,
    ) -> Result<(), String> {
        module.write_bitcode_to_path(path.as_ref());
        Ok(())
    }

    /// Link a shared library from the produced object file using the host C compiler.
    pub fn link_shared_library<P: AsRef<Path>, Q: AsRef<Path>>(
        &self,
        object_path: P,
        output_path: Q,
    ) -> Result<(), String> {
        let object_path = object_path.as_ref();
        let output_path = output_path.as_ref();
        let args = shared_library_args(object_path, output_path);
        let mut attempts = Vec::new();

        for compiler in candidate_compilers() {
            match Command::new(&compiler).args(&args).status() {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => attempts.push(format!("{} exited with {}", compiler, status)),
                Err(err) => attempts.push(format!("{} failed: {}", compiler, err)),
            }
        }

        Err(format!(
            "Failed to link shared library {}. Attempts: {}",
            output_path.display(),
            attempts.join("; ")
        ))
    }

    /// Target triple string for tooling.
    pub fn triple_string(&self) -> String {
        self.target_triple
            .as_str()
            .to_str()
            .map(|s| s.to_string())
            .unwrap_or_else(|_| "<unknown>".to_string())
    }
}

fn candidate_compilers() -> Vec<String> {
    let mut compilers = Vec::new();
    if let Ok(cc) = std::env::var("CC") {
        compilers.push(cc);
    }
    for fallback in ["cc", "clang", "gcc"] {
        if !compilers.iter().any(|existing| existing == fallback) {
            compilers.push(fallback.to_string());
        }
    }
    compilers
}

fn shared_library_args(object_path: &Path, output_path: &Path) -> Vec<OsString> {
    let mut args = Vec::new();
    if cfg!(target_os = "macos") {
        args.push(OsString::from("-dynamiclib"));
    } else {
        args.push(OsString::from("-shared"));
    }
    args.push(OsString::from("-o"));
    args.push(output_path.as_os_str().to_os_string());
    args.push(object_path.as_os_str().to_os_string());
    args
}
