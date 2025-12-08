use codegen_handler::*;
use handler::*;
use output_handler::*;
use parse_handler::*;
use std::env;
use std::path::PathBuf;
use symbol_table_handler::*;

mod bindings;
mod codegen;
mod parser;
mod token;
mod utils;

mod handler;
mod tests;

fn main() {
    let cli = CliOptions::from_args();
    let path = cli.source_path.clone();

    let content = match file_handler::FileHandler::read_source_file(&path) {
        Ok(content) => content,
        Err(_) => return,
    };

    OutputHandler::display_original_code(&content);
    ParseHandler::perform_lexical_analysis(&content);

    let program = match ParseHandler::parse_source_code(&content) {
        Ok(program) => program,
        Err(_) => return,
    };

    SymbolTableHandler::build_and_display_symbol_table(&program);
    CodeGenHandler::generate_ir_and_build(&program, &cli.build_options);
}

struct CliOptions {
    source_path: String,
    build_options: BuildOptions,
}

impl CliOptions {
    fn from_args() -> Self {
        let mut args = env::args().skip(1);
        let mut source_path = String::from("ComplexTest.gml");
        let mut output_dir = PathBuf::from("target/aot");
        let mut library_name = String::from("col_program");
        let mut emit_header = true;
        let mut emit_shared_library = true;
        let mut emit_bitcode = true;

        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--input" | "-i" => {
                    if let Some(path) = args.next() {
                        source_path = path;
                    }
                }
                "--out" | "-o" => {
                    if let Some(path) = args.next() {
                        output_dir = PathBuf::from(path);
                    }
                }
                "--lib" | "-l" => {
                    if let Some(name) = args.next() {
                        library_name = name;
                    }
                }
                "--no-header" => emit_header = false,
                "--no-shared" => emit_shared_library = false,
                "--no-bitcode" => emit_bitcode = false,
                other if !other.starts_with('-') && source_path == "ComplexTest.gml" => {
                    source_path = other.to_string();
                }
                _ => {}
            }
        }

        let build_options = BuildOptions {
            output_dir,
            library_name,
            emit_header,
            emit_bitcode,
            emit_shared_library,
        };

        Self {
            source_path,
            build_options,
        }
    }
}
