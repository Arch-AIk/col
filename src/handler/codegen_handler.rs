use crate::bindings;
use crate::codegen;
use crate::parser::*;
use inkwell::module::Module;
use owo_colors::OwoColorize;
use std::fs;
use std::path::PathBuf;

/// Build configuration for the AOT pipeline.
#[derive(Clone, Debug)]
pub struct BuildOptions {
    pub output_dir: PathBuf,
    pub library_name: String,
    pub emit_header: bool,
    pub emit_bitcode: bool,
    pub emit_shared_library: bool,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from("target/aot"),
            library_name: "col_program".into(),
            emit_header: true,
            emit_bitcode: true,
            emit_shared_library: true,
        }
    }
}

/// Handle code generation and artifact production.
pub struct CodeGenHandler;

impl CodeGenHandler {
    /// Generate LLVM IR and emit ahead-of-time artifacts.
    pub fn generate_ir_and_build(program: &program::Program, options: &BuildOptions) {
        println!("{}", "Generating LLVM IR...".green());
        let context = inkwell::context::Context::create();
        let mut ir_generator = codegen::ir_generator::IRGenerator::new(&context, "main_module");

        match program.accept(&mut ir_generator) {
            Ok(_) => {
                println!("{}", "IR Generation completed successfully!".green());

                crate::output_handler::OutputHandler::display_and_save_ir(&ir_generator);
                Self::verify_and_compile_module(ir_generator.get_module(), program, options);
            }
            Err(e) => {
                println!("{}", format!("IR Generation failed: {:?}", e).red());
            }
        }
    }

    fn verify_and_compile_module<'ctx>(
        module: &Module<'ctx>,
        program: &program::Program,
        options: &BuildOptions,
    ) {
        if let Err(errors) = module.verify() {
            println!("{}", "Module verification failed:".red());
            println!("{}", errors.to_string().red());
            return;
        }

        println!("{}", "Module verification passed!".green());
        if let Err(e) = Self::emit_artifacts(module, program, options) {
            println!("{}", format!("Failed to emit artifacts: {}", e).red());
        }
    }

    fn emit_artifacts<'ctx>(
        module: &Module<'ctx>,
        program: &program::Program,
        options: &BuildOptions,
    ) -> Result<(), String> {
        fs::create_dir_all(&options.output_dir)
            .map_err(|e| format!("Failed to create output directory: {}", e))?;

        let object_path = options
            .output_dir
            .join(format!("{}.o", options.library_name));
        let bitcode_path = options.emit_bitcode.then(|| {
            options
                .output_dir
                .join(format!("{}.bc", options.library_name))
        });
        let shared_path = options.emit_shared_library.then(|| {
            options.output_dir.join(format!(
                "{}.{}",
                options.library_name,
                shared_library_extension()
            ))
        });

        let triple_string = {
            let compiler = codegen::aot::AOTCompiler::new(module)?;
            compiler.write_object_file(module, &object_path)?;
            if let Some(path) = bitcode_path.as_ref() {
                compiler.write_bitcode(module, path)?;
            }
            if let Some(path) = shared_path.as_ref() {
                compiler.link_shared_library(&object_path, path)?;
            }
            compiler.triple_string()
        };

        println!(
            "{} {}",
            "Object file written to:".green(),
            object_path.display()
        );

        if let Some(path) = bitcode_path.as_ref() {
            println!("{} {}", "Bitcode file written to:".green(), path.display());
        }

        if let Some(path) = shared_path.as_ref() {
            println!(
                "{} {}",
                "Shared library generated at:".green(),
                path.display()
            );
        }

        if options.emit_header {
            let header_path = options
                .output_dir
                .join(format!("{}.h", options.library_name));
            bindings::write_c_header(program, &header_path, &options.library_name)
                .map_err(|e| format!("Failed to write header: {}", e))?;
            println!(
                "{} {}",
                "C header generated at:".green(),
                header_path.display()
            );
        }

        println!("{} {}", "Target triple:".green(), triple_string);

        Ok(())
    }
}

fn shared_library_extension() -> &'static str {
    if cfg!(target_os = "macos") {
        "dylib"
    } else if cfg!(target_os = "windows") {
        "dll"
    } else {
        "so"
    }
}
