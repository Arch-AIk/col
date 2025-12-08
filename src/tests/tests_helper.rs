use crate::codegen::aot::AOTCompiler;
use crate::codegen::ir_generator::{ENTRY_FUNCTION_NAME, IRGenerator};
use crate::parser::program::Program;
use crate::parser::program_parser;
use crate::token::Token;
use chumsky::{input::Stream, prelude::*};
use inkwell::context::Context;
use libloading::Library;
use logos::Logos;
use std::ffi::CString;
use tempfile::TempDir;

/// Helper function to parse GML source code into an AST
pub(crate) fn parse_gml(src: &str) -> Program {
    let token_iter = Token::lexer(src).spanned().map(|(tok, span)| match tok {
        Ok(tok) => (tok, span.into()),
        Err(_) => (Token::Error, span.into()),
    });
    let stream = Stream::from_iter(token_iter).map((0..src.len()).into(), |(t, s): (_, _)| (t, s));
    match program_parser().parse(stream).into_result() {
        Ok(p) => p,
        Err(errs) => panic!("Parse failed: {:?}", errs),
    }
}

/// Helper function to compile and execute GML code, returning the main function result
pub(crate) fn compile_and_execute(src: &str) -> Result<f64, String> {
    let library = compile_program(src)?;
    unsafe { library.call_function(ENTRY_FUNCTION_NAME, &[]) }
}

/// Helper function to compile and execute a function by name
pub(crate) fn compile_and_execute_function(
    src: &str,
    func_name: &str,
    args: &[f64],
) -> Result<f64, String> {
    let library = compile_program(src)?;
    unsafe { library.call_function(func_name, args) }
}

struct CompiledLibrary {
    library: Library,
    _temp_dir: TempDir,
}

impl CompiledLibrary {
    unsafe fn call_function(&self, name: &str, args: &[f64]) -> Result<f64, String> {
        let symbol_name =
            CString::new(name).map_err(|e| format!("Invalid symbol name '{}': {}", name, e))?;

        match args.len() {
            0 => {
                let func: libloading::Symbol<unsafe extern "C" fn() -> f64> =
                    unsafe { self.library.get(symbol_name.as_bytes_with_nul()) }
                        .map_err(|e| format!("Failed to load symbol '{}': {}", name, e))?;
                Ok(unsafe { func() })
            }
            1 => {
                let func: libloading::Symbol<unsafe extern "C" fn(f64) -> f64> =
                    unsafe { self.library.get(symbol_name.as_bytes_with_nul()) }
                        .map_err(|e| format!("Failed to load symbol '{}': {}", name, e))?;
                Ok(unsafe { func(args[0]) })
            }
            2 => {
                let func: libloading::Symbol<unsafe extern "C" fn(f64, f64) -> f64> =
                    unsafe { self.library.get(symbol_name.as_bytes_with_nul()) }
                        .map_err(|e| format!("Failed to load symbol '{}': {}", name, e))?;
                Ok(unsafe { func(args[0], args[1]) })
            }
            _ => Err(format!("Unsupported number of arguments: {}", args.len())),
        }
    }
}

fn compile_program(src: &str) -> Result<CompiledLibrary, String> {
    let program = parse_gml(src);
    let context = Context::create();
    let temp_dir = tempfile::tempdir().map_err(|e| format!("Failed to create temp dir: {}", e))?;
    let object_path = temp_dir.path().join("program.o");
    let shared_path = temp_dir
        .path()
        .join(format!("program.{}", shared_library_extension()));

    {
        let mut ir_generator = IRGenerator::new(&context, "test_module");
        program
            .accept(&mut ir_generator)
            .map_err(|e| format!("IR generation failed: {:?}", e))?;
        ir_generator
            .get_module()
            .verify()
            .map_err(|e| format!("Module verification failed: {}", e))?;

        let module = ir_generator.get_module();
        let compiler = AOTCompiler::new(module)?;
        compiler
            .write_object_file(module, &object_path)
            .map_err(|e| format!("Failed to write object file: {}", e))?;
        compiler
            .link_shared_library(&object_path, &shared_path)
            .map_err(|e| format!("Failed to link shared library: {}", e))?;
    }

    let library = unsafe {
        Library::new(&shared_path).map_err(|e| format!("Failed to load shared library: {}", e))?
    };

    Ok(CompiledLibrary {
        library,
        _temp_dir: temp_dir,
    })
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
